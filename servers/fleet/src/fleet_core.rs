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
use std::sync::Arc;

use crate::overrides::{OverrideKind, Overrides};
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
    AlarmRecovery as WireAlarmRecovery, Capabilities, CapabilityId, ContactOffset, DOORS_CONTRACT,
    DoorPass, EquipmentStep, Interrupt, Kinematics, LoadAboard, REJOIN_CONTRACT,
    REJOIN_MAX_OFF_AXIS_RAD, REJOIN_REACH_M, ROUTE_WINDOW_CONTRACT, ReclaimAction, ReclaimVerdict,
    ReportedAlarm, RobotFaultState, RobotRunState, RobotTaskEvent, TaskBinding, TaskSpec,
    TransferDirection, capability,
};
use probe_host_interface::{
    HostEndReason, HostEquipmentFailure, HostInterfacePort, HostOrder, HostOrderState,
    OrderStatusReport,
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

use crate::dock_fit::{self, Dock};
use crate::drive_shadow::{
    Along, LinkBy, ON_LINK_M, Place, first_shadowed, index_places, links_by_near, on_the_way,
    places, standing_off_route, touching, whole_link,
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
use crate::payload_deadlines::PayloadDeadlines;
use crate::payload_fit::{self, PayloadFacts};
use crate::payload_hold::{
    EndReason, EvidenceGrade, HeldOutcome, Hold, HoldError, PayloadJudgement, PayloadPlace,
    Redirect, Settlement,
};
use crate::persist::{FleetPersistSnapshot, RecoveryPolicy, recovery_policy_for};
use crate::readiness::{ClockFrame, ClockLevel, ClockTolerance, Readiness, Unready};
use crate::robot_handover::{HandoverInput, HandoverTracker, InitIntent};
use crate::site_policy::{
    ChargeDone, ExceptionReport, GiveWayTo, HeldOnStop, LadenYield, SitePolicy, TargetNaming,
    WorkDone,
};
use crate::task::{Task, TaskDag, TaskState};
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
    /// Derived: where the nodes of the graph above lie, to snap a point to the
    /// nearest of them without reading them all. Shared, not held inline: the
    /// world rides in the fleet loop's future, which stays small.
    nearest: Arc<crate::node_grid::NodeGrid>,
    /// Derived: where the links of the graph above pass, to tell a point near
    /// one of them without reading them all. Shared for the same reason.
    links_near: Arc<crate::link_grid::LinkGrid>,
    /// Derived: the least a route on the graph above costs per straight metre
    /// (see [`cost_floor`]), so a straight run bounds a route's cost from below.
    cost_floor: f64,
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
    /// Derived: the two-way lanes of the graph above, which traffic lets be
    /// driven one way at a time.
    lanes: Lanes,
    /// Derived: the ids of the wait nodes ([`Self::wait_nodes`]), sorted. Each
    /// idle robot asks every tick whether it stands on one, so they are not
    /// sifted out of the whole graph each time.
    wait_nodes: Vec<String>,
    /// Derived: the links that start or end at each node of the graph above,
    /// for a robot standing short of a node to be read on the link it stands
    /// on ([`Self::standing_short_of`]) without a pass over every link.
    node_links: HashMap<String, Vec<crate::drive_shadow::LinkKey>>,
    /// Derived: the top speed (m/s) of each link of the graph above, by its
    /// `from` node and then its `to` node, for a release window to read the
    /// links of a route without a pass over every link.
    link_speeds: HashMap<String, HashMap<String, f64>>,
    /// Derived with the robots that drive the graph above: the nodes traffic
    /// holds together. Worked out again for a new graph or new robots.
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
/// it must not stop inside, and since when (sim ms) the robot has said it holds
/// less. It only ever grows. See ADR-103.
#[derive(Debug, Clone)]
struct RouteRelease {
    task: Uuid,
    attempt: u32,
    until: usize,
    revision: u32,
    floor: usize,
    doors: Vec<(usize, usize)>,
    short_since: Option<u64>,
}

/// The way a robot not heard from was let drive of a route that ended while it
/// was not heard: the route, the task it was for and the furthest index let
/// go. Its task ended, but the robot may not have heard it end and drives on to
/// the end of what it was let drive; node holds keep that way until the robot
/// is heard and no longer runs the task. See ADR-103.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct UnheardWay {
    task: Uuid,
    route: Vec<String>,
    until: usize,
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
    held: Vec<String>,
    window: usize,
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
/// way ahead, or one stopped and let go by Pause and Resume, with the zones its
/// next hop asks for.
#[derive(Debug)]
enum TrafficTurn {
    Release(ReleaseStep),
    Hop(Uuid, Vec<String>),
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

/// How far past a node's arrival radius a robot still stands at the node, in
/// metres. A robot halts as it comes within the radius, so a robot that has
/// arrived stands on the circle's edge, its reported pose a hair either side
/// of it: judged on the radius alone, a robot stopped at a node may stand at
/// none, and what it holds or blocks goes unread.
const NODE_AT_SLACK_M: f64 = 0.05;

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
/// the robot keeps after being told to stop (`ended_kept`). See ADR-051.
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
/// was: it was on it, or too near to stop short of it, when it was switched
/// off (see [`FleetCore::steer_off_switched`]). Noted on the timeline for the
/// person who switched it off; it stands as no alarm. See ADR-068.
pub const SWITCHED_OFF_PASSED_CODE: &str = "robot_passed_switched_off";

/// A robot's `SoC` fell off the charger faster than any battery drains: by
/// [`SOC_JUMP`] within [`SOC_JUMP_WINDOW_MS`], as a battery swap, a correction
/// of its battery management or a reset of its state makes. Its drain reading
/// starts again from the new level (see [`FleetCore::read_drain`]). Noted on
/// the timeline for a person to tell which it was; it stands as no alarm.
pub const SOC_FELL_CODE: &str = "robot_soc_fell";

/// A robot needs charging and has had no charge cycle for
/// [`CHARGE_WAITING_AFTER_MS`], for none of the reasons the other charge alarms
/// name (a payload aboard, no charger it fits, a stopped or failed charge, a
/// fault): every charger it fits is taken (`no_free_charger`), it waits for a
/// charger handed to it (`handed`), or it is moving aside or to a wait node
/// (`moving_aside`). It is not wrong in itself, as chargers are fewer than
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
/// order is not lost to something that may pass.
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

/// Alarm code standing on a robot whose circuit breaker has tripped: it failed
/// its work enough times in a row that the fleet gives it none, pinned work to
/// it included. Clears when the breaker does, by a success, a resumed hold or a
/// person releasing it.
pub const BREAKER_TRIPPED_CODE: &str = "robot_circuit_breaker_tripped";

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
    /// The nodes idle robots with no wait node to go to stand on, each with
    /// its robot (see [`FleetCore::idle_with_nowhere`]): drives keep off them,
    /// or wait.
    idle: BTreeMap<String, Uuid>,
    /// Drives every route of which runs through `idle`, with the robots there.
    behind_idle: Vec<(Uuid, Vec<Uuid>)>,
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
}

/// Where a robot that gives way moves: a wait node, reached keeping off the
/// nodes the robots it faced hold.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct GiveWay {
    node: String,
    off: BTreeSet<String>,
}

/// The order in which the robots of a ring are asked to give way, first
/// first: the least urgent order, then a robot that carries nothing, then the
/// one that has waited less, then the lowest id. See ADR-103.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct YieldRank {
    /// The order's priority (higher = more urgent).
    priority: u32,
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
    /// Whether the robot has reported since the fleet registered it. Until it
    /// has, it is neither silent nor settling, and everything else here that a
    /// report brings is a placeholder: it says nothing of what the robot runs,
    /// holds or has dropped.
    pub heard: bool,
    /// Doubts on the robot's link and how far it was heard steadily since,
    /// readable however long ago the doubt was.
    pub link: crate::session::LinkMarks,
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
    /// How the robot drives now: its speed and the limits it reports it
    /// drives by. The drive shadow reads how far it covers before it stands.
    pub drive: crate::drive_shadow::DriveNow,
    /// How far along that route the robot says it holds a release: the index
    /// of the node it may drive up to. `None` when it does not say. See
    /// ADR-103.
    pub released_until: Option<usize>,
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
    /// Whether the robot reports a protective field breached: it stands until
    /// the field stays clear. An observation, not a fault. See ADR-097.
    pub field_violation: bool,
    /// Whether the robot's key is on automatic. A robot just turned back to it
    /// is not moved until a person has had time to step away. See ADR-107.
    pub automatic: bool,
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
    /// Sim time (ms) and position the robot was last heard at.
    last_ms: u64,
    last_xy: (f64, f64),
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
#[derive(Debug)]
struct HeldBy {
    waiting: Uuid,
    route: Vec<String>,
    zones: Vec<String>,
    field: Option<FieldAhead>,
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
    place: PayloadPlace,
    /// The failed equipment handshake it ended on, if one ended it.
    equipment: Option<HostEquipmentFailure>,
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
    /// See [`set_claim_window_ms`](Self::set_claim_window_ms).
    claim_window_ms: u64,
    /// Robots standing off the route network this tick, held out of assignment.
    off_graph: HashSet<Uuid>,
    /// Robots standing on a link they can leave by no way without turning this
    /// tick, held out of assignment. See [`STRANDED_ON_LINK_CODE`].
    stranded: HashSet<Uuid>,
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
    /// The way each robot not heard from was let drive of a route that ended
    /// while it was not heard, held until it is heard and no longer runs that
    /// route's task.
    unheard_ways: HashMap<Uuid, UnheardWay>,
    /// The [`unheard_ways`](Self::unheard_ways) a restart read back whose
    /// robot has not been heard since, each with the sim time (ms) past which
    /// the way is let go; `None` until the hand-over is in.
    unheard_restored: HashMap<Uuid, Option<u64>>,
    /// The robots a restart read back the fleet's own moves of (see
    /// [`FleetCore::settle_restored_own_moves`]) that have not been heard
    /// since, each with the sim time (ms) past which the moves are let go;
    /// `None` until the hand-over is in.
    own_moves_restored: HashMap<Uuid, Option<u64>>,
    /// Work whose dispatch had no answer, each with the robot it went to: held
    /// for that robot, and the robot for it, until the robot is heard.
    unanswered: HashMap<Uuid, Uuid>,
    /// The [`unanswered`](Self::unanswered) work whose robot has been seen
    /// silent or settling since: only a steady report after that settles it.
    unanswered_doubted: HashSet<Uuid>,
    /// The doubt on its robot's link each [`unanswered`](Self::unanswered)
    /// work waits for the robot to be heard steadily after
    /// ([`RobotInput::link`]), noted from the first report read after the
    /// hold. 0 for work a restart read back: any steady report of the robot
    /// postdates that dispatch.
    unanswered_marks: HashMap<Uuid, u64>,
    /// The [`unanswered`](Self::unanswered) work a restart read back, each
    /// with the sim time (ms) past which its robot, not heard since, is taken
    /// for gone and the work offered again; `None` until the hand-over is in.
    /// A robot is not listed until it connects again.
    unanswered_restored: HashMap<Uuid, Option<u64>>,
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
    /// Cleared when the mission reaches a terminal state.
    mission_robot: HashMap<MissionId, Uuid>,
    /// Robots that carried a mission to its end since the runtime last took
    /// them ([`Self::take_mission_successes`]): the work went well, so their
    /// circuit breakers start counting again. A task completed on the way is
    /// not this.
    mission_successes: Vec<Uuid>,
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
    /// The doors each task out now drives through, by task id, from its
    /// dispatch until it ends. See ADR-102.
    task_doors: HashMap<Uuid, Vec<String>>,
    /// The doors a task's robot failed to open in front of, by task id: the
    /// task's next route keeps round them. See ADR-102.
    door_detours: HashMap<Uuid, BTreeSet<String>>,
    /// The nodes a task was sent round, by task id: robots stood on them with
    /// no way on while the task's robot waited for them. Its robot let the
    /// task go for it, and its next route keeps off them. See ADR-103.
    reroutes: HashMap<Uuid, BTreeSet<String>>,
    /// The cancels out to send a task round, by task id, each with the nodes
    /// the task is to keep off once its robot answers. One that did not reach
    /// the robot is dropped, so the next tick's judgement sends it again: kept,
    /// it would stand for a cancel the robot never got, and none would follow.
    reroute_cancels: HashMap<Uuid, BTreeSet<String>>,
    /// The cancels out to make a robot give way, by task id, each with where it
    /// is to move once it answers. One that did not reach the robot is dropped,
    /// as a reroute cancel is. See [`FleetCore::give_way`].
    yield_cancels: HashMap<Uuid, GiveWay>,
    /// Robots on their way to a wait node to give way, each with the task it
    /// let go: the task is offered again once the move has ended, so the robot
    /// sets off from the wait node. Offered while it moves, it would go back to
    /// the robot where it faced the other, and the two would face again.
    giving_way: HashMap<Uuid, Uuid>,
    /// Robots on a move to give way, of whatever work they let go, each with
    /// the move's task. See [`FleetCore::gave_way_in_vain`].
    aside_moves: HashMap<Uuid, Uuid>,
    /// The robots [`FleetCore::reroute_blocked`] found this tick held by
    /// robots in their way with no way round them.
    no_way_round: HashSet<Uuid>,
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
    restored_own_routes: HashMap<Uuid, (Uuid, Vec<String>)>,
    /// Where the fleet last changed each robot's course of its own accord:
    /// once the robot has turned there, the fleet changes its course there no
    /// more until it has reached another node, but for a robot that would
    /// stand for good, after [`SAME_NODE_CHANGE_AFTER_MS`]. See ADR-106.
    changed_at: HashMap<Uuid, CourseChange>,
    /// Since when (sim ms) each robot held short of another's node or lane has
    /// waited at that node.
    node_wait_since: HashMap<Uuid, (String, u64)>,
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
    /// The robots traffic holds this tick, each with the zones it waits for.
    traffic_waits: HashMap<Uuid, Vec<ZoneWait>>,
    /// The robots whose release was held short of another robot's node this
    /// tick, each with that node.
    node_waits: HashMap<Uuid, NodeWait>,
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
    /// Since when (sim ms) each robot has reported a protective field
    /// breached, without a break.
    field_stopped_since: HashMap<Uuid, u64>,
    /// How long (sim ms) a robot holding a move may make no progress before
    /// [`DRIVE_STALLED_CODE`] stands.
    drive_stall_timeout_ms: u64,
    /// How long (sim ms) a robot may stay silent holding work before its
    /// [`COMMS_LOST_CODE`] alarm turns Danger.
    comms_danger_after_ms: u64,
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
    /// Robots [`DISPATCH_REFUSED_CODE`] stands for.
    refusing: BTreeSet<Uuid>,
    /// Picks and drops held back last tick because their robot lacks the PIO
    /// module the port asks for.
    unequipped: HashSet<Uuid>,
    /// Missions whose robot reports none of their work, with the sim time that
    /// was first seen. See [`watch_lost_work`](Self::watch_lost_work).
    lost_work: HashMap<MissionId, u64>,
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
    /// Tasks a robot no longer holds that its session is to forget, handed out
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
    /// Each robot told to stop an ended task it reported, with what starts
    /// its grace.
    ended_stops: HashMap<(Uuid, Uuid), EndedStop>,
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
use world::{body_reach, hold_let_on, joins_links, robot_outline, stands_in};
mod doors;
use doors::{door_spans, keep_out_of_doors};
mod charging;
use charging::{arrival_soc, charge_rate, clearly_sooner, fell_faster_than_drains};
mod charge_watch;
mod traffic;
use traffic::drives_by_release;
mod shadow;
use shadow::{stopping_way, stopping_way_by};
mod stalls;
use stalls::drive_ms;
mod allocation;
mod intake;
pub use intake::unreadable_orders_alarm;
mod alarms;
mod setup;
pub use setup::default_max_live_orders;
mod congestion;
mod dispatch;
mod give_way;
mod holds;
mod interrupts;
mod lifecycle;
mod node_holds;
mod order_end;
mod parking;
mod progress;
mod rejoin;
mod restart_state;
mod speed_cap;
mod sw_update;
mod tick;
mod views;
mod wait_rings;

pub use congestion::BusyWeights;

#[cfg(test)]
mod traffic_bench;

#[cfg(test)]
mod wait_bench;

#[cfg(test)]
pub(crate) mod tests {
    use super::alarms::{to_domain_alarm, utc_offset_text};
    use super::charging::failed_charge_reason;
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

    pub(super) fn node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            enabled: true,
            id: id.to_string(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
        }
    }

    pub(super) fn link(id: &str, from: &str, to: &str) -> RouteLink {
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
    pub(super) fn two_way(id: &str, a: &str, b: &str) -> [RouteLink; 2] {
        [link(id, a, b), link(&format!("{id}~r"), b, a)]
    }

    /// How many routes `core` holds, each judged known to the world's graph or
    /// not as a pass over its nodes judges it now.
    fn routes_judged(core: &FleetCore) -> usize {
        let world = core.world.as_ref().expect("a world");
        assert_eq!(core.route_known.len(), core.routes.len());
        for (robot, route) in &core.routes {
            assert_eq!(
                core.route_known.get(robot),
                Some(&world.knows(route)),
                "{route:?}"
            );
        }
        core.routes.len()
    }

    pub(super) fn square_zone(id: &str, x0: f64, x1: f64) -> Zone {
        Zone {
            enabled: true,
            id: id.to_string(),
            label: None,
            polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
            tags: vec![],
            rules_ref: None,
            work_instruction_ref: None,
            wait_models: Vec::new(),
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

    pub(super) fn core_with_world() -> FleetCore {
        let (graph, zones) = line_world();
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    pub(super) fn nav_mission_to(target: &str) -> (Mission, Uuid) {
        let task = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target(target);
        let task_uuid = task.id().as_uuid();
        let dag = TaskDag::new(vec![task]).unwrap();
        (Mission::new(MissionSpec::new("m"), dag), task_uuid)
    }

    pub(super) fn input(robot_id: Uuid, x: f64, y: f64, available: bool) -> RobotInput {
        RobotInput {
            robot_id,
            serial_number: None,
            capabilities: nav_caps(),
            available,
            silent: false,
            settling: false,
            link: crate::session::LinkMarks::default(),
            tripped: false,
            battery: 1.0,
            position: (x, y),
            localized: true,
            paused: false,
            task_events: Vec::new(),
            reported_task: None,
            reported_executing: None,
            route_next: None,
            drive: crate::drive_shadow::DriveNow::default(),
            released_until: None,
            speed_cap: None,
            theta: 0.0,
            run_state: RobotRunState::Idle,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
            frame_alarms: Vec::new(),
            reported_fault: RobotFaultState::None,
            reported_load: None,
            doors_left_open: Vec::new(),
            system_reset_refusals: Vec::new(),
            heard: true,
            ending_for_system_reset: false,
            field_violation: false,
            automatic: true,
            longer_side_m: None,
            model_id: None,
            handover: HandoverInput::default(),
            footprint: None,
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
            params: std::collections::BTreeMap::new(),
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

    /// A robot's alarm reaches the panel and its raise event with the params the
    /// robot gave it. Reported again at the same grade with other params, it
    /// stands with those and raises no second event.
    #[test]
    fn a_reported_alarm_keeps_its_params() {
        use probe_fleet_interface::ReportedAlarm;
        let late = |count: &str| ReportedAlarm {
            code: "RT_TICKS_LATE".into(),
            grade: WireAlarmGrade::Caution,
            message: String::new(),
            recovery: WireAlarmRecovery::Auto,
            blocks_work: None,
            category: None,
            params: std::collections::BTreeMap::from([(
                "threads".to_owned(),
                format!("control {count}"),
            )]),
        };
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let mut report = input(robot, 0.0, 0.0, true);
        report.reported_alarms = vec![late("3")];
        core.begin_tick(std::slice::from_ref(&report));
        let raised = |core: &FleetCore| -> Vec<std::collections::BTreeMap<String, String>> {
            core.event_log()
                .events()
                .iter()
                .filter_map(|e| match e {
                    ProbeEvent::AlarmRaised {
                        alarm_code, params, ..
                    } if alarm_code == "RT_TICKS_LATE" => Some(params.clone()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(raised(&core).len(), 1);
        assert_eq!(raised(&core)[0]["threads"], "control 3");

        report.reported_alarms = vec![late("5")];
        core.begin_tick(std::slice::from_ref(&report));
        assert_eq!(raised(&core).len(), 1, "no second raise");
        let standing = core
            .active_alarms()
            .find(|a| a.code.as_str() == "RT_TICKS_LATE")
            .expect("standing");
        assert_eq!(standing.params["threads"], "control 5");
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
            params: std::collections::BTreeMap::new(),
        };
        let mut core = core_with_world();
        let robot = Uuid::new_v4();

        // A report that breaks the invariant (ADR-055): an active alarm, but the
        // robot reads healthy (fault = None) — healthy, yet an e-stop alarm.
        let mut inconsistent = input(robot, 0.0, 0.0, true);
        inconsistent.reported_alarms = vec![estop()];
        inconsistent.frame_alarms = vec![estop()];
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
        consistent.frame_alarms = vec![estop()];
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
        paused.frame_alarms = paused.reported_alarms.clone();
        paused.reported_fault = RobotFaultState::None;
        core.begin_tick(&[paused]);
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == MISMATCH_CODE),
            "a pausing alarm with no fault is consistent"
        );
    }

    /// An alarm the fleet holds on after the robot dropped it is not what the
    /// robot reported with its fault: a robot that clears its e-stop and its
    /// fault in one report does not read as one that contradicts itself while
    /// the dropped alarm is held.
    #[test]
    fn an_alarm_held_after_the_robot_dropped_it_is_not_a_mismatch() {
        let estop = ReportedAlarm {
            code: "estop_activated".into(),
            grade: WireAlarmGrade::Emergency,
            message: "E-stop".into(),
            recovery: WireAlarmRecovery::Manual,
            blocks_work: None,
            category: None,
            params: std::collections::BTreeMap::new(),
        };
        let mut core = core_with_world();
        let robot = Uuid::new_v4();

        let mut stopped = input(robot, 0.0, 0.0, true);
        stopped.reported_alarms = vec![estop.clone()];
        stopped.frame_alarms = vec![estop.clone()];
        stopped.reported_fault = RobotFaultState::EmergencyStop;
        core.begin_tick(&[stopped]);

        let mut reset = input(robot, 0.0, 0.0, true);
        reset.reported_alarms = vec![estop];
        reset.reported_fault = RobotFaultState::None;
        core.begin_tick(&[reset]);

        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == MISMATCH_CODE),
            "a held alarm is not checked against the fault of a later report"
        );
    }

    pub(super) fn task_mismatch(core: &FleetCore, robot: Uuid) -> Option<String> {
        core.active_alarms()
            .find(|a| a.code.as_str() == "robot_task_mismatch" && a.source == robot.to_string())
            .map(|a| a.params.get("variant").cloned().unwrap_or_default())
    }

    pub(super) fn stop_sent(decision: &TickDecision, robot: Uuid, task: Uuid) -> bool {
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

    fn refused_alarm(core: &FleetCore, robot: Uuid) -> Option<String> {
        core.active_alarms()
            .find(|a| a.code.as_str() == DISPATCH_REFUSED_CODE && a.source == robot.to_string())
            .map(|a| a.params.get("reason").cloned().unwrap_or_default())
    }

    /// The route the fleet took for work a robot refused or never got goes,
    /// while it is still that work's: kept, it holds nodes no robot drives to,
    /// or stands in for the route of work the robot runs.
    #[test]
    fn a_route_taken_for_work_not_taken_goes() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let idle = input(robot, 0.0, 0.0, true);
        let decision = core.begin_tick(std::slice::from_ref(&idle));
        assert!(decision.dispatches.iter().any(|d| d.task_uuid == task));
        assert!(core.route_of(robot).is_some());
        core.refuse_dispatch(task, robot, "busy");
        assert_eq!(core.route_of(robot), None, "refused");
        core.finish_tick();

        let running = Uuid::new_v4();
        let route: Vec<String> = ["A", "M", "B"].map(str::to_owned).to_vec();
        core.take_route(robot, running, route.clone(), (0.0, 0.0));
        core.dispatch_not_taken(task, robot);
        assert_eq!(
            core.route_of(robot),
            Some(route.as_slice()),
            "another task's route"
        );
    }

    /// Work whose dispatch had no answer is held for its robot until the robot
    /// is heard: it may have taken it with the answer lost, and given to
    /// another the work would run twice. Heard on it, the robot took it; heard
    /// off it, it did not, and the work goes out again.
    #[test]
    fn work_a_dispatch_had_no_answer_for_waits_for_its_robot_to_be_heard() {
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let scene = || {
            let mut core = core_with_world();
            let (mission, task) = nav_mission_to("B");
            core.submit_mission(mission).unwrap();
            let d = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
            assert!(
                d.dispatches
                    .iter()
                    .any(|d| d.task_uuid == task && d.robot_id == robot)
            );
            core.dispatch_unanswered(task, robot);
            core.finish_tick();
            (core, task)
        };

        let (mut core, task) = scene();
        let silent = RobotInput {
            silent: true,
            ..input(robot, 0.0, 0.0, false)
        };
        let d = core.begin_tick(&[silent, input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().all(|d| d.task_uuid != task),
            "held for it: {:?}",
            d.dispatches
        );
        core.finish_tick();
        let on_it = RobotInput {
            reported_task: Some(task),
            reported_executing: Some(task),
            ..input(robot, 0.0, 0.0, false)
        };
        let d = core.begin_tick(&[on_it, input(other, 0.0, 0.0, true)]);
        assert!(d.dispatches.iter().all(|d| d.task_uuid != task));
        assert_eq!(core.task_robot.get(&task), Some(&robot), "it took it");
        core.finish_tick();

        let (mut core, task) = scene();
        let doubted = RobotInput {
            settling: true,
            ..input(robot, 0.0, 0.0, false)
        };
        core.begin_tick(&[doubted, input(other, 0.0, 0.0, true)]);
        core.finish_tick();
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().any(|d| d.task_uuid == task),
            "off it: out again {:?}",
            d.dispatches
        );
    }

    /// A fleet that restarts holds the work a robot may have taken while the
    /// robot is only registered again: what stands for it until it reports is
    /// not a report of being off the work.
    #[test]
    fn work_held_across_a_restart_is_not_freed_before_its_robot_reports() {
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-HELD");
        let task = before
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        before.dispatch_unanswered(task, robot);
        before.finish_tick();

        let mut core = core_with_world();
        core.restore(through_the_ledger(&before, &[]));
        assert_eq!(core.unanswered.get(&task), Some(&robot), "read back");
        let registered = RobotInput {
            heard: false,
            ..input(robot, 0.0, 0.0, false)
        };
        let d = core.begin_tick(&[registered, input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().all(|d| d.task_uuid != task),
            "held for it: {:?}",
            d.dispatches
        );
    }

    /// A missing answer puts the robot's link in doubt, which its reports show
    /// as settling once its session takes it in. A report from before that,
    /// still steady and off the work, may predate the dispatch reaching the
    /// robot over a link quiet for less than the offline threshold: it frees
    /// nothing. The work goes out again only once the robot has been seen in
    /// doubt and then heard steadily off it.
    #[test]
    fn work_held_for_want_of_an_answer_is_not_freed_by_a_report_from_before_the_doubt() {
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.dispatch_unanswered(task, robot);
        core.finish_tick();

        let held = |d: &TickDecision| d.dispatches.iter().all(|d| d.task_uuid != task);
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
        assert!(held(&d), "a steady report from before: {:?}", d.dispatches);
        core.finish_tick();

        let doubted = RobotInput {
            settling: true,
            ..input(robot, 0.0, 0.0, false)
        };
        let d = core.begin_tick(&[doubted, input(other, 0.0, 0.0, true)]);
        assert!(held(&d), "in doubt: {:?}", d.dispatches);
        core.finish_tick();

        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().any(|d| d.task_uuid == task),
            "heard steadily off it: out again {:?}",
            d.dispatches
        );
    }

    /// A robot heard again after going quiet may speak before it has started
    /// the work held for it: its first reports come from before. Until it is
    /// heard steadily, being off the work says nothing, and the work stays
    /// held; given to another it would run twice, split between two robots.
    #[test]
    fn work_held_for_a_robot_heard_again_waits_until_it_is_heard_steadily() {
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.dispatch_unanswered(task, robot);
        core.finish_tick();
        let silent = RobotInput {
            silent: true,
            ..input(robot, 0.0, 0.0, false)
        };
        core.begin_tick(&[silent, input(other, 0.0, 0.0, true)]);
        core.finish_tick();

        let first_word = RobotInput {
            settling: true,
            ..input(robot, 0.0, 0.0, false)
        };
        let d = core.begin_tick(&[first_word, input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().all(|d| d.task_uuid != task),
            "still held: {:?}",
            d.dispatches
        );
        core.finish_tick();

        let on_it = RobotInput {
            settling: true,
            reported_task: Some(task),
            reported_executing: Some(task),
            ..input(robot, 0.0, 0.0, false)
        };
        let d = core.begin_tick(&[on_it, input(other, 0.0, 0.0, true)]);
        assert!(d.dispatches.iter().all(|d| d.task_uuid != task));
        assert_eq!(core.task_robot.get(&task), Some(&robot), "it took it");
    }

    /// A tick that reads the robot only after its doubt has passed and it is
    /// heard steadily again never sees it settling. Its link's marks say it
    /// was heard steadily since the doubt the missing answer put on it, so
    /// the work goes out again; marks from before that doubt free nothing.
    #[test]
    fn work_held_for_want_of_an_answer_is_freed_by_the_links_marks_however_late_it_is_read() {
        use crate::session::LinkMarks;
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let scene = || {
            let mut core = core_with_world();
            let (mission, task) = nav_mission_to("B");
            core.submit_mission(mission).unwrap();
            core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
            core.dispatch_unanswered(task, robot);
            core.finish_tick();
            (core, task)
        };
        let marked = |doubted, steady| RobotInput {
            link: LinkMarks { doubted, steady },
            ..input(robot, 0.0, 0.0, true)
        };

        let (mut core, task) = scene();
        let d = core.begin_tick(&[marked(2, 1), input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().all(|d| d.task_uuid != task),
            "steady only since an earlier doubt: {:?}",
            d.dispatches
        );
        core.finish_tick();
        let d = core.begin_tick(&[marked(2, 2), input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().any(|d| d.task_uuid == task),
            "heard steadily since its doubt: out again {:?}",
            d.dispatches
        );

        let (mut core, task) = scene();
        let d = core.begin_tick(&[marked(1, 1), input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().any(|d| d.task_uuid == task),
            "first read already steady since the doubt: {:?}",
            d.dispatches
        );
    }

    /// Work held for a robot whose dispatch had no answer stays held for it
    /// across a restart: the new process waits for that robot to connect and
    /// settles the work by its first steady report, which comes after the
    /// dispatch. Not heard within the claim window after the hand-over, the
    /// robot is taken for gone and the work goes out again.
    #[test]
    fn work_held_for_want_of_an_answer_stays_held_across_a_restart() {
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-UNANSWERED");
        let task = before
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        before.dispatch_unanswered(task, robot);
        before.finish_tick();
        let restarted = || {
            let mut core = core_with_world();
            core.set_claim_window_ms(1_000);
            core.restore(through_the_ledger(&before, &[]));
            core
        };

        let mut core = restarted();
        let d = core.begin_tick(&[input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().all(|d| d.task_uuid != task),
            "held while its robot has not connected: {:?}",
            d.dispatches
        );
        core.finish_tick();
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().any(|d| d.task_uuid == task),
            "heard off it after the restart: out again {:?}",
            d.dispatches
        );

        let mut core = restarted();
        tick_n(&mut core, 2, &[input(other, 0.0, 0.0, false)]);
        assert!(core.unanswered.contains_key(&task), "within the window");
        core.clock.advance(1_000).unwrap();
        let d = core.begin_tick(&[input(other, 0.0, 0.0, true)]);
        assert!(
            d.dispatches.iter().any(|d| d.task_uuid == task),
            "its robot never came back: out again {:?}",
            d.dispatches
        );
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

    /// Work that ended is still known once it leaves memory: a robot reporting
    /// it later is told to stop, not taken for a stranger.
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

    pub(super) fn silent(robot: Uuid) -> RobotInput {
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

    /// A robot heard again but not yet steadily keeps its comms alarm and gets
    /// no work: a link flickering at the threshold would otherwise clear and
    /// raise the alarm on every report and hand work to a robot about to drop.
    #[test]
    fn a_robot_heard_again_keeps_its_alarm_and_gets_no_work_until_it_settles() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[silent(robot)]);
        assert!(comms_lost_alarm(&core, robot).is_some());

        let mut settling = input(robot, 5.0, 0.0, false);
        settling.settling = true;
        let decision = core.begin_tick(&[settling]);
        assert!(
            comms_lost_alarm(&core, robot).is_some(),
            "cleared on the first report after the silence"
        );
        assert!(decision.dispatches.is_empty(), "work for a settling robot");

        let decision = core.begin_tick(&[input(robot, 5.0, 0.0, true)]);
        assert!(comms_lost_alarm(&core, robot).is_none(), "heard steadily");
        assert_eq!(decision.dispatches.len(), 1, "the waiting work goes out");
    }

    /// A robot silent past the danger threshold while it holds work has its
    /// alarm turned Danger and keeps the work; one that went silent holding
    /// nothing stays at Warning however long it is gone.
    #[test]
    fn a_robot_silent_past_the_danger_threshold_holding_work_is_alarmed_danger() {
        let mut core = core_with_world();
        core.set_comms_danger_after_ms(1_000);
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let holder = Uuid::new_v4();
        let idle = Uuid::new_v4();
        let decision =
            core.begin_tick(&[input(holder, 0.0, 0.0, true), input(idle, 5.0, 0.0, false)]);
        assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
        core.confirm_dispatch(task, holder);
        core.finish_tick();

        let ticks = usize::try_from(1_000 / DEFAULT_TICK_DT_MS).expect("a small count");
        for _ in 0..ticks {
            core.begin_tick(&[silent(holder), silent(idle)]);
            core.finish_tick();
        }
        let grade = |core: &FleetCore, robot| comms_lost_alarm(core, robot).map(|a| a.grade);
        assert_eq!(grade(&core, holder), Some(AlarmGrade::Warning), "early");

        core.begin_tick(&[silent(holder), silent(idle)]);
        core.finish_tick();
        let alarm = comms_lost_alarm(&core, holder).expect("an alarm stands");
        assert_eq!(alarm.grade, AlarmGrade::Danger);
        assert_eq!(
            alarm.params.get("variant").map(String::as_str),
            Some("holding")
        );
        assert_eq!(
            grade(&core, idle),
            Some(AlarmGrade::Warning),
            "holds nothing"
        );
        assert_eq!(core.robot_of_task(task), Some(holder), "the work stays");
    }

    /// The timeline notes of `wanted` about `robot`, each by its params. Every one
    /// must stand as no alarm.
    fn noted(core: &FleetCore, wanted: &str, robot: Uuid) -> Vec<BTreeMap<String, String>> {
        core.event_log()
            .events()
            .iter()
            .filter_map(|e| match e {
                ProbeEvent::AlarmRaised {
                    alarm_code,
                    source,
                    params,
                    standing,
                    ..
                } if alarm_code == wanted && *source == robot.to_string() => {
                    assert!(!standing, "{wanted} stands as no alarm");
                    Some(params.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// `robot` on `boot`, its frames carrying the refusal `seq` for `reason`.
    fn refusing(
        robot: Uuid,
        boot: &str,
        seq: u32,
        reason: probe_fleet_interface::SystemResetRefusalReason,
    ) -> RobotInput {
        let mut said = input(robot, 5.0, 0.0, true);
        said.handover.report.boot_id = Some(boot.to_owned());
        said.system_reset_refusals = vec![crate::snapshot::BootRefusal {
            boot_id: Some(boot.to_owned()),
            refusal: probe_fleet_interface::SystemResetRefusal { seq, reason },
        }];
        said
    }

    /// A refused system reset is noted once, with its reason, however many ticks
    /// see it; another refusal of the boot, or the same count on a later boot, is
    /// a new one. None stands as an alarm.
    #[test]
    fn a_refused_system_reset_is_noted_once_with_its_reason_and_stands_as_no_alarm() {
        use probe_fleet_interface::SystemResetRefusalReason as Reason;
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        for _ in 0..2 {
            core.begin_tick(&[refusing(robot, "b1", 1, Reason::Moving)]);
            core.finish_tick();
        }
        let notes = noted(&core, SYSTEM_RESET_REFUSED_CODE, robot);
        assert_eq!(notes.len(), 1, "noted once");
        assert_eq!(notes[0]["variant"], "moving");

        core.begin_tick(&[refusing(robot, "b1", 2, Reason::Unknown)]);
        core.finish_tick();
        core.begin_tick(&[refusing(robot, "b2", 1, Reason::NoAgent)]);
        core.finish_tick();
        let variants: Vec<String> = noted(&core, SYSTEM_RESET_REFUSED_CODE, robot)
            .into_iter()
            .map(|mut params| params.remove("variant").unwrap_or_default())
            .collect();
        assert_eq!(variants, ["moving", "unknown", "no_agent"]);
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == SYSTEM_RESET_REFUSED_CODE),
            "no alarm stands"
        );
    }

    /// A system reset the robot took is noted once per boot however many frames
    /// carry its ending, and again for a later boot's. None stands as an alarm.
    #[test]
    fn a_system_reset_is_noted_once_per_boot() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let on = |boot: &str, ending: bool| {
            let mut said = input(robot, 5.0, 0.0, true);
            said.handover.report.boot_id = Some(boot.to_owned());
            said.ending_for_system_reset = ending;
            said
        };
        core.begin_tick(&[on("b1", false)]);
        core.finish_tick();
        assert!(noted(&core, SYSTEM_RESET_CODE, robot).is_empty());
        for _ in 0..3 {
            core.begin_tick(&[on("b1", true)]);
            core.finish_tick();
        }
        assert_eq!(noted(&core, SYSTEM_RESET_CODE, robot).len(), 1, "once");
        core.begin_tick(&[on("b2", false)]);
        core.finish_tick();
        core.begin_tick(&[on("b2", true)]);
        core.finish_tick();
        assert_eq!(noted(&core, SYSTEM_RESET_CODE, robot).len(), 2, "per boot");
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == SYSTEM_RESET_CODE),
            "no alarm stands"
        );
    }

    /// A robot silent after its last report said it took a system reset keeps
    /// its comms alarm, read as the restart: the restart may fail. One past the
    /// danger threshold while it holds work reads as holding work first.
    #[test]
    fn a_robot_silent_after_a_system_reset_reads_as_restarting_and_still_alarms() {
        let mut core = core_with_world();
        core.set_comms_danger_after_ms(1_000);
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let holder = Uuid::new_v4();
        let idle = Uuid::new_v4();
        let decision =
            core.begin_tick(&[input(holder, 0.0, 0.0, true), input(idle, 5.0, 0.0, false)]);
        assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
        core.confirm_dispatch(task, holder);
        core.finish_tick();

        let restarting = |robot| {
            let mut quiet = silent(robot);
            quiet.ending_for_system_reset = true;
            quiet
        };
        let read = |core: &FleetCore, robot| {
            comms_lost_alarm(core, robot).map(|a| (a.grade, a.params.get("variant").cloned()))
        };
        let restart = Some((AlarmGrade::Warning, Some("system_reset".to_owned())));
        core.begin_tick(&[restarting(holder), restarting(idle)]);
        core.finish_tick();
        assert_eq!(read(&core, idle), restart);
        assert_eq!(read(&core, holder), restart, "early");

        let ticks = usize::try_from(1_000 / DEFAULT_TICK_DT_MS).expect("a small count");
        for _ in 0..ticks {
            core.begin_tick(&[restarting(holder), restarting(idle)]);
            core.finish_tick();
        }
        assert_eq!(
            read(&core, holder),
            Some((AlarmGrade::Danger, Some("holding".to_owned())))
        );
        assert_eq!(read(&core, idle), restart, "holds nothing");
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
        assert_eq!(routes_judged(core), 1, "the route of the drive sent");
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
            let reach = Reach {
                follows_curves,
                ..Reach::any()
            };
            world.route_for("A", "B", &reach).unwrap().total_cost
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
            assert_eq!(
                world.nearest_service_point("A", &Reach::any()),
                Some("D"),
                "{tag:?}"
            );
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
                .nearest_service_point("A", &Reach::any()),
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

    /// Work goes to the robot that reaches it soonest, not the first listed:
    /// with a robot at each end of the line world, a drive to `B` goes to the
    /// robot standing at `B`, listed second. A robot standing where no route
    /// reaches the work is passed over for one a route reaches, though listed
    /// first, and no alarm stands for a route not found. See ADR-109.
    #[test]
    fn work_goes_to_the_robot_that_reaches_it_soonest() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let (at_a, at_b) = (Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[input(at_a, 0.0, 0.0, true), input(at_b, 20.0, 0.0, true)]);
        assert_eq!(d.dispatches.len(), 1);
        assert_eq!(d.dispatches[0].robot_id, at_b, "the robot at B");

        let mut core = core_with_world();
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let links = graph.links().to_vec();
        core.set_world(RouteGraph::from_nodes_and_links(nodes, &links), zones);
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let (islanded, at_a) = (Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[
            input(islanded, 100.0, 0.0, true),
            input(at_a, 0.0, 0.0, true),
        ]);
        assert_eq!(d.dispatches.len(), 1);
        assert_eq!(d.dispatches[0].robot_id, at_a, "the robot a route reaches");
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE),
            "no route was looked for in vain"
        );
    }

    /// `A` (0, 0) → `M` (10, 0) → `B` (20, 0) straight but limited to 0.2 m/s,
    /// a way round it at full speed with two right-angle corners, `A` → `U`
    /// (0, 5) → `V` (20, 5) → `B`, and `F` (50, 0) → `B` straight at full speed.
    fn core_with_a_slow_straight_way() -> FleetCore {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
            node("U", 0.0, 5.0),
            node("V", 20.0, 5.0),
            node("F", 50.0, 0.0),
        ];
        let slow = |id: &str, from: &str, to: &str| RouteLink {
            speed_limit: Some(0.2),
            ..link(id, from, to)
        };
        let links = [
            slow("AM", "A", "M"),
            slow("MB", "M", "B"),
            link("AU", "A", "U"),
            link("UV", "U", "V"),
            link("VB", "V", "B"),
            link("FB", "F", "B"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![]);
        core.set_drive_times(GradeTimes {
            by_time: true,
            ..GradeTimes::default()
        });
        core
    }

    /// A drive costed by time is routed the way that takes the robot the least
    /// time: round the slow links, though the way along them is shorter. See
    /// ADR-109.
    #[test]
    fn a_drive_is_routed_the_quickest_way_not_the_shortest() {
        let mut core = core_with_a_slow_straight_way();
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.route("A", "B").unwrap().node_ids,
            ["A", "M", "B"],
            "the shortest way"
        );
        assert_eq!(
            dispatched_route(&mut core, "B"),
            serde_json::json!(["A", "U", "V", "B"])
        );

        // A robot slower than the limit gains nothing by going round.
        let mut crawling = core_with_a_slow_straight_way();
        let slow = DriveTimes {
            cruise_mm_s: 100,
            ..GradeTimes::default().pivots
        };
        crawling.set_drive_times(GradeTimes {
            pivots: slow,
            steers: slow,
            by_time: true,
        });
        // The live layer rebuilds the world; the times set stay.
        crawling.set_overrides(Overrides::from_wire([("node", "F", false)]));
        assert_eq!(
            dispatched_route(&mut crawling, "B"),
            serde_json::json!(["A", "M", "B"]),
            "the times set are the times routed by"
        );

        // Costed by metres, the route is the shortest and work goes to the
        // robot nearest by route.
        let by_metres = || {
            let mut core = core_with_a_slow_straight_way();
            core.set_drive_times(GradeTimes {
                by_time: false,
                ..GradeTimes::default()
            });
            core
        };
        assert_eq!(
            dispatched_route(&mut by_metres(), "B"),
            serde_json::json!(["A", "M", "B"])
        );
        let mut core = by_metres();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let (near, far) = (Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[input(far, 50.0, 0.0, true), input(near, 10.0, 0.0, true)]);
        assert_eq!(d.dispatches[0].robot_id, near, "the robot at M");
    }

    /// A robot on `A` (0, 0) → `B` (10, 0), limited to 0.2 m/s, inside a zone
    /// routes keep out of round both, is estimated for the work at `G`
    /// (10, 10) as it is planned: the rest of the slow link, the turn at `B`
    /// and the way on. So estimated, a robot at `F` (40, 10) outside the zone
    /// is the quicker and takes the work. A restricted and a safety zone
    /// alike. See ADR-109.
    #[test]
    fn a_link_start_inside_a_zone_kept_out_of_is_estimated_as_it_is_planned() {
        for tag in [ZoneTaxonomy::Restricted, ZoneTaxonomy::Safety] {
            let nodes = vec![
                node("A", 0.0, 0.0),
                node("B", 10.0, 0.0),
                node("G", 10.0, 10.0),
                node("F", 40.0, 10.0),
            ];
            let links = [
                RouteLink {
                    speed_limit: Some(0.2),
                    ..link("AB", "A", "B")
                },
                link("BG", "B", "G"),
                link("FG", "F", "G"),
            ];
            let graph = RouteGraph::from_nodes_and_links(nodes, &links);
            let zone = Zone {
                polygon: Polygon::new(vec![[-1.0, -1.0], [11.0, -1.0], [11.0, 1.0], [-1.0, 1.0]]),
                tags: vec![tag],
                ..square_zone("K", 0.0, 0.0)
            };
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph, vec![zone]);
            core.set_drive_times(GradeTimes {
                by_time: true,
                ..GradeTimes::default()
            });
            let r = input(Uuid::new_v4(), 5.0, 0.0, true);
            let s = input(Uuid::new_v4(), 40.0, 10.0, true);
            {
                let world = core.world.as_ref().expect("a world");
                let reach = Reach::of(&r);
                let back = world.costs_back("G", world.closed_toward("G", &reach), &reach);
                let exits = world.exits(&r, Bound::To("G"));
                let estimated = world.cost_from(&exits, "G", &reach, &back).expect("a way");
                let travel = world.travel(&reach);
                let planned = world
                    .graph
                    .time_to_far_end(("A", "B"), 5.0, &travel, &world.costing.busy.seconds)
                    .expect("a link")
                    + world
                        .quickest_route_arriving(("A", "B"), "G", &reach)
                        .expect("a route")
                        .total_cost;
                assert!(
                    (estimated - planned).abs() < 1e-6,
                    "{tag:?}: estimated {estimated}, planned {planned}"
                );
            }
            let (mission, _) = nav_mission_to("G");
            core.submit_mission(mission).unwrap();
            let d = core.begin_tick(&[r, s.clone()]);
            assert_eq!(d.dispatches.len(), 1, "{tag:?}: {d:?}");
            assert_eq!(d.dispatches[0].robot_id, s.robot_id, "{tag:?}");
        }
    }

    /// Work goes to the robot that gets there soonest, not the one nearest by
    /// route: the robot at `M` is 10 m from `B` along a link limited to
    /// 0.2 m/s, the one at `F` 30 m at full speed. See ADR-109.
    #[test]
    fn work_goes_to_the_robot_that_drives_there_soonest_not_the_nearest() {
        let mut core = core_with_a_slow_straight_way();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let (near, far) = (Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[input(near, 10.0, 0.0, true), input(far, 50.0, 0.0, true)]);
        assert_eq!(d.dispatches.len(), 1);
        assert_eq!(d.dispatches[0].robot_id, far, "the robot at F");
    }

    /// Robot 1 at `A` sent to `B` and robot 2 at `B` sent to `A` on the line
    /// world, each across the middle zone `ZM`: each is given its work while the
    /// other is not free to take it, as the robot already at a place would be
    /// given the work there. Robot 1 is given its work first, robot 2 the tick
    /// after, as robot 1 is routed into `ZM`. Returns the two robots and their
    /// missions.
    fn sent_across(core: &mut FleetCore) -> ([Uuid; 2], [Uuid; 2]) {
        let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
        let (m1, _) = nav_mission_to("B");
        let m1_id = m1.id().as_uuid();
        core.submit_mission(m1).unwrap();
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true)]);
        assert_eq!(d1.dispatches.len(), 1);
        for intent in &d1.dispatches {
            core.confirm_dispatch(intent.task_uuid, intent.robot_id);
        }
        let (m2, _) = nav_mission_to("A");
        let m2_id = m2.id().as_uuid();
        core.submit_mission(m2).unwrap();
        let d2 = core.begin_tick(&[input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, true)]);
        assert_eq!(d2.dispatches.len(), 1);
        assert_eq!(d2.dispatches[0].robot_id, r2);
        for intent in &d2.dispatches {
            core.confirm_dispatch(intent.task_uuid, intent.robot_id);
        }
        assert!(d2.interrupts.is_empty(), "{:?}", d2.interrupts);
        ([r1, r2], [m1_id, m2_id])
    }

    #[test]
    fn two_robots_contend_a_zone_one_waits() {
        let mut core = core_with_world();
        let ([r1, r2], _) = sent_across(&mut core);

        // Both at their ends, routed, both want the middle zone ZM. Robot 1
        // holds it, asked first, and robot 2 waits: Pause r2.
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
                wait_models: Vec::new(),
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
    pub(super) fn on_its_way(mut core: FleetCore, to: &str) -> (FleetCore, Uuid) {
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

    /// A node on a zone's edge is in the zone for a robot standing there,
    /// whichever way its centre reads, and so is one its body reaches over the
    /// edge from; one further off is not.
    #[test]
    fn a_robot_standing_on_or_over_a_zone_edge_stands_in_the_zone() {
        let zone = Polygon::new(vec![[6.0, 6.0], [22.0, 6.0], [22.0, 34.0], [6.0, 34.0]]);
        assert!(stands_in(&zone, (14.0, 20.0), 0.0));
        assert!(stands_in(&zone, (22.0, 17.0), 0.0), "on the edge");
        assert!(stands_in(&zone, (22.0 + 1e-9, 17.0), 0.0), "just past it");
        assert!(
            stands_in(&zone, (22.5, 17.0), 0.6),
            "its body over the edge"
        );
        assert!(!stands_in(&zone, (22.5, 17.0), 0.3));
        assert!(!stands_in(&zone, (32.0, 7.0), 0.6));
    }

    /// A robot moved aside that has turned for the move is not called back for
    /// work at the node it was moved aside from, where a second change of
    /// course would turn it twice in a row; once at another node, it is, and
    /// takes the work once it lets the move go: the work moves it on. Moved
    /// aside again first, it would be busy at every allocation, called back and
    /// moved aside for good. See ADR-106.
    #[test]
    fn a_robot_moved_aside_and_called_back_takes_the_work() {
        let (mut core, going) = on_its_way(push_core(), "B");
        let idle = Uuid::new_v4();
        let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
        let aside = d.dispatches.iter().find(|d| d.robot_id == idle).unwrap();
        let aside = aside.task_uuid;
        core.confirm_dispatch(aside, idle);

        let (mission, _) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();
        let turned = RobotInput {
            theta: 1.0,
            ..input(idle, 10.0, 0.0, false)
        };
        let d = core.begin_tick(&[input(going, 0.0, 0.0, false), turned]);
        assert!(
            !sent_to(&d, idle, &Interrupt::CancelTask { task_id: aside }),
            "not at the node it was moved aside from: {:?}",
            d.interrupts
        );
        let d = core.begin_tick(&[
            input(going, 0.0, 0.0, false),
            input(idle, 10.0, 10.0, false),
        ]);
        assert!(
            sent_to(&d, idle, &Interrupt::CancelTask { task_id: aside }),
            "{:?}",
            d.interrupts
        );

        let let_go = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: idle,
            task_id: aside,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let d = core.begin_tick(&[
            input(going, 0.0, 0.0, false),
            RobotInput {
                task_events: vec![let_go],
                ..input(idle, 10.0, 0.0, true)
            },
        ]);
        assert_eq!(moves_sent(&d, idle), ["A"]);
    }

    /// Two robots routed into ZM from opposite ends, after the tick that held the
    /// second back. Returns the core, the robot let through and the robot held.
    fn contended() -> (FleetCore, Uuid, Uuid) {
        let mut core = core_with_world();
        let ([r1, r2], _) = sent_across(&mut core);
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
        let ([r1, r2], [_, m2_id]) = sent_across(&mut core);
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

    /// A robot that carries a mission to its end is named once, for the
    /// runtime to clear its breaker: work done, not a task done on the way.
    #[test]
    fn a_mission_carried_to_its_end_names_its_robot_once() {
        let mut core = core_with_world();
        let (mission, leg) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.confirm_dispatch(leg, robot);
        core.finish_tick();
        assert!(core.take_mission_successes().is_empty());

        let mut done = input(robot, 10.0, 0.0, true);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: leg,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: leg,
        });
        core.begin_tick(&[done]);
        core.finish_tick();
        assert_eq!(core.take_mission_successes(), [robot]);
        assert!(core.take_mission_successes().is_empty());
    }

    /// A tripped robot is given no work, so an alarm stands on it while the
    /// breaker holds and comes down once it is cleared. A silent robot's stays
    /// as it was: the fleet knows nothing new of it.
    #[test]
    fn a_tripped_robot_has_an_alarm_standing_until_its_breaker_clears() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let on = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == BREAKER_TRIPPED_CODE && a.source == robot.to_string())
        };

        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert!(!on(&core));

        let mut tripped = input(robot, 0.0, 0.0, false);
        tripped.tripped = true;
        core.begin_tick(&[tripped.clone()]);
        assert!(on(&core));

        let mut quiet = tripped;
        quiet.tripped = false;
        quiet.silent = true;
        core.begin_tick(&[quiet]);
        assert!(on(&core));

        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert!(!on(&core));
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
    pub(super) fn charge_core() -> FleetCore {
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

    pub(super) fn charge_input(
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
            settling: false,
            link: crate::session::LinkMarks::default(),
            tripped: false,
            battery,
            position: (x, y),
            localized: true,
            paused: false,
            task_events: events,
            reported_task: None,
            reported_executing: None,
            route_next: None,
            drive: crate::drive_shadow::DriveNow::default(),
            released_until: None,
            speed_cap: None,
            theta: 0.0,
            run_state: RobotRunState::Idle,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
            frame_alarms: Vec::new(),
            reported_fault: RobotFaultState::None,
            reported_load: None,
            doors_left_open: Vec::new(),
            system_reset_refusals: Vec::new(),
            heard: true,
            ending_for_system_reset: false,
            field_violation: false,
            automatic: true,
            longer_side_m: None,
            model_id: None,
            handover: HandoverInput::default(),
            footprint: None,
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

    /// A robot that needs charging is sent to the free charger it reaches
    /// soonest, not the first listed; and with fewer chargers free than robots
    /// that need one, the lowest charge goes first.
    #[test]
    fn a_robot_is_sent_to_the_charger_it_reaches_soonest_and_the_lowest_first() {
        let (graph, zones) = line_world();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_charger(Box::new(StubCharger::new("far", (20.0, 0.0), 7_000.0)))
        .with_charger(Box::new(StubCharger::new("near", (0.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 4.0, 0.0, true, 0.2, vec![])]);
        let to = d
            .dispatches
            .iter()
            .find(|i| i.robot_id == robot)
            .and_then(|i| i.spec.target.as_ref().map(TaskBinding::place));
        assert_eq!(to, Some("A"), "{:?}", d.dispatches);

        let (low, lower) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = charge_core();
        let d = core.begin_tick(&[
            charge_input(low, 0.0, 0.0, true, 0.25, vec![]),
            charge_input(lower, 10.0, 0.0, true, 0.1, vec![]),
        ]);
        let sent: Vec<Uuid> = d.dispatches.iter().map(|i| i.robot_id).collect();
        assert_eq!(sent, [lower], "the lowest first");
    }

    /// Above [`CHARGE_HELD_DANGER_SOC`] a free charger goes to the robot that
    /// reaches it soonest, not the lowest, so it does not stand idle while a
    /// robot crosses the site to it; time already waited counts against the
    /// drive, so the farther robot goes once it has waited long enough.
    #[test]
    fn a_free_charger_goes_to_the_robot_that_reaches_it_soonest_net_of_its_wait() {
        let (far_lower, nearer) = (Uuid::new_v4(), Uuid::new_v4());
        let robots = [
            charge_input(far_lower, 0.0, 0.0, true, 0.2, vec![]),
            charge_input(nearer, 10.0, 0.0, true, 0.25, vec![]),
        ];
        let sent = |core: &mut FleetCore| -> Vec<Uuid> {
            let d = core.begin_tick(&robots);
            d.dispatches.iter().map(|i| i.robot_id).collect()
        };

        let mut core = charge_core();
        assert_eq!(sent(&mut core), [nearer], "the sooner first");

        let mut core = charge_core();
        core.clock.advance(600_000).unwrap();
        core.charge_waiting_since.insert(far_lower, 0);
        assert_eq!(
            sent(&mut core),
            [far_lower],
            "a long wait outweighs the drive"
        );
    }

    /// A robot its battery slows takes as much longer to reach a charger, and
    /// the charger goes to the robot that is there first by that.
    #[test]
    fn a_free_charger_goes_by_the_drive_at_the_pace_the_battery_leaves() {
        let (slowed_nearer, farther) = (Uuid::new_v4(), Uuid::new_v4());
        let mut slowed = charge_input(slowed_nearer, 10.0, 0.0, true, 0.2, vec![]);
        let sent = |slowed: &RobotInput| -> Vec<Uuid> {
            let mut core = charge_core();
            let robots = [
                slowed.clone(),
                charge_input(farther, 0.0, 0.0, true, 0.25, vec![]),
            ];
            let d = core.begin_tick(&robots);
            d.dispatches.iter().map(|i| i.robot_id).collect()
        };
        assert_eq!(sent(&slowed), [slowed_nearer], "at full pace, the nearer");
        let cruise = charge_core()
            .world
            .as_ref()
            .expect("a world")
            .travel(&Reach::of(&slowed))
            .cruise_mps;
        slowed.drive.top = Some(cruise / 3.0);
        assert_eq!(
            sent(&slowed),
            [farther],
            "a third of the pace makes the nearer later"
        );
    }

    /// Robots as soon at a charger and as low share it by robot id, whatever
    /// order they are read in.
    #[test]
    fn robots_tied_for_a_charger_share_it_by_robot_id() {
        let (first, second) = (Uuid::from_u128(1), Uuid::from_u128(2));
        for flipped in [false, true] {
            let mut robots = vec![
                charge_input(first, 0.0, 0.0, true, 0.2, vec![]),
                charge_input(second, 0.0, 0.0, true, 0.2, vec![]),
            ];
            if flipped {
                robots.reverse();
            }
            let mut core = charge_core();
            let d = core.begin_tick(&robots);
            let sent: Vec<Uuid> = d.dispatches.iter().map(|i| i.robot_id).collect();
            assert_eq!(sent, [first], "read flipped: {flipped}");
        }
    }

    /// A charger that reports itself free but whose driver rejects every
    /// reservation.
    struct RefusingCharger(StubCharger);

    impl ChargerPort for RefusingCharger {
        fn id(&self) -> &ChargerId {
            self.0.id()
        }
        fn position(&self) -> (f64, f64) {
            self.0.position()
        }
        fn readout(&self) -> probe_charger::ChargerReadout {
            self.0.readout()
        }
        fn set_desired(&self, _: ChargeCommand) -> Result<(), probe_charger::ChargerError> {
            Err(probe_charger::ChargerError::Unavailable(
                "refuses".to_owned(),
            ))
        }
        fn desired(&self) -> ChargeCommand {
            self.0.desired()
        }
    }

    /// A charger that rejects its reservation keeps no robot from the others,
    /// for robots that wait and for those low enough to go first.
    #[test]
    fn a_charger_that_rejects_its_reservation_keeps_no_robot_from_the_others() {
        for battery in [0.2, 0.1] {
            let (graph, zones) = line_world();
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph, zones)
            .with_charger(Box::new(RefusingCharger(StubCharger::new(
                "near",
                (10.0, 0.0),
                7_000.0,
            ))))
            .with_charger(Box::new(StubCharger::new("far", (20.0, 0.0), 7_000.0)))
            .with_energy_policy(0.3, 0.9);
            let (one, other) = (Uuid::new_v4(), Uuid::new_v4());
            let d = core.begin_tick(&[
                charge_input(one, 0.0, 0.0, true, battery, vec![]),
                charge_input(other, 0.0, 0.0, true, battery + 0.01, vec![]),
            ]);
            assert_eq!(d.dispatches.len(), 1, "{battery}: {:?}", d.dispatches);
            let sent = d.dispatches[0].robot_id;
            assert_eq!(
                core.charge_assignments[&sent].charger.as_str(),
                "far",
                "{battery}"
            );
        }
    }

    /// A robot that needs charging takes no new work while it waits for a
    /// charger: given work, it would drain on past the threshold job after job
    /// and never reach one. On a site with no charger it works on.
    #[test]
    fn a_robot_that_needs_charging_takes_no_new_work_while_it_waits_for_a_charger() {
        let (low, on_the_charger) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = charge_core();
        let (mission, _) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(&[
            charge_input(low, 0.0, 0.0, true, 0.2, vec![]),
            charge_input(on_the_charger, 20.0, 0.0, false, 0.8, vec![]),
        ]);
        assert!(
            d.dispatches.iter().all(|i| i.robot_id != low),
            "{:?}",
            d.dispatches
        );

        let (graph, zones) = line_world();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_energy_policy(0.3, 0.9);
        let (mission, _) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(&[charge_input(low, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches.len(), 1, "no charger: {:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, low);
    }

    /// Work no other robot can take lets a charging robot go once it holds
    /// [`WORK_FROM_CHARGE_SOC`]: its charge ends as one that reached its
    /// target does. Below that it charges on, and with a free robot the work
    /// goes to that one.
    #[test]
    fn work_no_other_robot_can_take_lets_a_charging_robot_go() {
        let tick = |soc: f64, spare: bool| {
            let robot = Uuid::new_v4();
            let mut core = charge_core();
            core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
            core.charge_assignments
                .get_mut(&robot)
                .expect("a charge cycle")
                .stage = ChargeStage::Charging;
            let (mission, _) = nav_mission_to("M");
            core.submit_mission(mission).unwrap();
            let mut inputs = vec![charge_input(robot, 20.0, 0.0, false, soc, vec![])];
            if spare {
                inputs.push(charge_input(Uuid::new_v4(), 0.0, 0.0, true, 0.8, vec![]));
            }
            let d = core.begin_tick(&inputs);
            let charge_task = core.charge_assignments[&robot].charge_task;
            let cancelled = d.interrupts.iter().any(|i| {
                i.robot_id == robot
                    && i.interrupt
                        == Interrupt::CancelTask {
                            task_id: charge_task,
                        }
            });
            (cancelled, core.charge_assignments[&robot].stage)
        };
        assert_eq!(tick(0.85, false), (true, ChargeStage::Releasing));
        assert_eq!(
            tick(0.75, false),
            (false, ChargeStage::Charging),
            "below the floor"
        );
        assert_eq!(
            tick(0.85, true),
            (false, ChargeStage::Charging),
            "a free robot"
        );
    }

    /// The site's policy sets the charge thresholds: the least charge a
    /// charging robot is let go at for work goes by its
    /// `charge.release_for_work_soc`, not the default.
    #[test]
    fn the_policy_sets_the_least_charge_a_robot_is_let_go_for_work_at() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.set_charge_policy(&probe_fleet_interface::policy::Charge {
            release_for_work_soc: 0.7,
            ..probe_fleet_interface::policy::Charge::default()
        });
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::Charging;
        let (mission, _) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.75, vec![])]);
        assert_eq!(
            core.charge_assignments[&robot].stage,
            ChargeStage::Releasing,
            "0.75 is past the site's 0.7"
        );
    }

    /// A robot on its way to a wait node that cannot be called back, its move
    /// not yet accepted, counts for no work: a charging robot is let go for
    /// the work instead. One that can be called back is called, and the
    /// charging robot charges on.
    #[test]
    fn a_robot_that_cannot_be_called_back_does_not_keep_a_charging_robot_on_its_charger() {
        let run = |accepted: bool| {
            let (charging, moving) = (Uuid::new_v4(), Uuid::new_v4());
            let mut core = charge_core();
            core.begin_tick(&[charge_input(charging, 0.0, 0.0, true, 0.2, vec![])]);
            core.charge_assignments
                .get_mut(&charging)
                .expect("a charge cycle")
                .stage = ChargeStage::Charging;
            core.wait_moves.insert(
                moving,
                ParkMove {
                    task: Uuid::new_v4(),
                    node: "A".to_owned(),
                    accepted,
                    keeps_off_ends: false,
                },
            );
            let (mission, _) = nav_mission_to("M");
            core.submit_mission(mission).unwrap();
            let d = core.begin_tick(&[
                charge_input(charging, 20.0, 0.0, false, 0.85, vec![]),
                charge_input(moving, 10.0, 0.0, false, 0.8, vec![]),
            ]);
            let charge_task = core.charge_assignments[&charging].charge_task;
            d.interrupts.iter().any(|i| {
                i.robot_id == charging
                    && i.interrupt
                        == Interrupt::CancelTask {
                            task_id: charge_task,
                        }
            })
        };
        assert!(run(false), "not accepted: the charging robot is let go");
        assert!(!run(true), "accepted: the robot on its way is called back");
    }

    /// A [`charge_core`] with `robot` charging on its charger.
    fn charging_core(robot: Uuid) -> FleetCore {
        let mut core = charge_core();
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::Charging;
        core
    }

    /// A charge whose `SoC` does not rise for [`CHARGE_NOT_RISING_MS`] is
    /// ended as failed, to be tried again after a wait; one that keeps rising,
    /// however slowly, goes on.
    #[test]
    fn a_charge_that_does_not_rise_is_ended_as_failed() {
        let ticks = usize::try_from(CHARGE_NOT_RISING_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
        let run = |rising: bool| {
            let robot = Uuid::new_v4();
            let mut core = charging_core(robot);
            let charge_task = core.charge_assignments[&robot].charge_task;
            let mut cancelled = false;
            for i in 0..ticks {
                #[allow(clippy::cast_precision_loss, reason = "a few thousand ticks")]
                let soc = if rising {
                    0.3 + i as f64 * 0.000_02
                } else {
                    0.5
                };
                let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, soc, vec![])]);
                core.finish_tick();
                cancelled |= d.interrupts.iter().any(|i| {
                    i.interrupt
                        == Interrupt::CancelTask {
                            task_id: charge_task,
                        }
                });
            }
            let reason = core.failed_charges.get(&robot).map(|f| f.reason.clone());
            (cancelled, reason)
        };
        assert_eq!(run(false), (true, Some(CHARGE_NOT_RISING.to_owned())));
        assert_eq!(run(true), (false, None), "rising slowly");
    }

    /// A failed handshake with the charger is recorded with its cause, so the
    /// operator sees what to look at; any other failure with its error as is.
    #[test]
    fn a_failed_charge_handshake_is_recorded_with_its_cause() {
        use probe_fleet_interface::equipment::PayloadHolder;
        let handshake = HandshakeFailure {
            phase: TransferPhase::Before,
            stage: 2,
            branch: None,
            cause: Some(HandshakeCause::NoSignal),
            retries_used: 0,
            payload: PayloadHolder::Robot,
        };
        assert_eq!(
            failed_charge_reason("handshake", Some(&handshake)),
            "handshake:no_signal"
        );
        let unknown = HandshakeFailure {
            cause: None,
            ..handshake
        };
        assert_eq!(
            failed_charge_reason("handshake", Some(&unknown)),
            "handshake"
        );
        assert_eq!(failed_charge_reason("path_failed", None), "path_failed");
    }

    /// A charge whose `SoC` jumps by [`SOC_JUMP`] within a window stands
    /// [`CHARGE_SOC_JUMP_CODE`] and goes on; the alarm clears once the robot
    /// charges to its target.
    #[test]
    fn a_soc_jump_while_charging_stands_an_alarm_until_the_next_full_charge() {
        let robot = Uuid::new_v4();
        let mut core = charging_core(robot);
        let jump_alarm = |core: &FleetCore| {
            core.active_alarms()
                .find(|a| a.code.as_str() == CHARGE_SOC_JUMP_CODE && a.source == robot.to_string())
                .map(|a| a.grade)
        };
        for soc in [0.40, 0.52, 0.53] {
            core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, soc, vec![])]);
            core.finish_tick();
        }
        assert_eq!(jump_alarm(&core), Some(AlarmGrade::Warning));
        assert_eq!(
            core.charge_assignments[&robot].stage,
            ChargeStage::Charging,
            "the charge goes on"
        );
        for _ in 0..2 {
            core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.95, vec![])]);
            core.finish_tick();
        }
        assert_eq!(jump_alarm(&core), None, "charged to its target");
    }

    /// A robot's drain off the charger is read from its `SoC` once
    /// [`DRAIN_READ_AFTER_MS`] has passed.
    #[test]
    fn a_robots_drain_is_read_off_the_charger() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let ticks = usize::try_from(DRAIN_READ_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 1;
        for i in 0..=ticks {
            #[allow(clippy::cast_precision_loss, reason = "a few hundred ticks")]
            let soc = 0.8 - i as f64 * 0.000_01;
            core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, soc, vec![])]);
            core.finish_tick();
        }
        #[allow(clippy::cast_precision_loss, reason = "a tick is 200 ms")]
        let per_ms = 0.000_01 / DEFAULT_TICK_DT_MS as f64;
        let rate = core.drain_rates[&robot];
        assert!(
            (rate / per_ms - 1.0).abs() < 0.05,
            "{rate} against {per_ms}"
        );
    }

    /// A robot that stood a while and then drove is read apart: what it
    /// drains standing from the window it stood through, what it drains
    /// driving from the one it drove through.
    #[test]
    fn what_a_robot_drains_driving_is_read_apart_from_standing() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let window = DRAIN_READ_AFTER_MS / DEFAULT_TICK_DT_MS;
        let (stand_step, drive_step) = (0.000_001, 0.000_02);
        let mut soc = 0.8;
        for _ in 0..=window {
            soc -= stand_step;
            core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, soc, vec![])]);
            core.finish_tick();
        }
        for i in 1..=window {
            soc -= drive_step;
            // 1 m/s, back and forth along the line.
            #[allow(clippy::cast_precision_loss, reason = "a few hundred ticks")]
            let x = (i % 100) as f64 * 0.2;
            core.begin_tick(&[charge_input(robot, x, 0.0, true, soc, vec![])]);
            core.finish_tick();
        }
        #[allow(clippy::cast_precision_loss, reason = "a tick is 200 ms")]
        let per_ms = |step: f64| step / DEFAULT_TICK_DT_MS as f64;
        let near = |rate: f64, step: f64| (rate / per_ms(step) - 1.0).abs() < 0.05;
        let stand = core.stand_drains[&robot];
        assert!(near(stand, stand_step), "standing {stand}");
        let drive = core.drive_drains[&robot];
        assert!(near(drive, drive_step), "driving {drive}");
    }

    /// A fall of `SoC` off the charger faster than any battery drains, as a
    /// battery swap, a correction of the robot's battery management or a reset
    /// of its state makes, is no drain: the reading starts again from the new
    /// level, and the fall is noted on the timeline for a person to tell which
    /// it was. Read as drain, it would make every trip to a charger look late.
    #[test]
    fn a_fall_of_charge_no_battery_drains_at_is_no_drain() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let window = DRAIN_READ_AFTER_MS / DEFAULT_TICK_DT_MS;
        let step = 0.000_001;
        let mut soc = 0.8;
        let mut events = Vec::new();
        for i in 0..=window + 10 {
            soc -= step;
            if i == 5 {
                soc = 0.3;
            }
            core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, soc, vec![])]);
            core.finish_tick();
            events.extend(core.take_events());
        }
        #[allow(clippy::cast_precision_loss, reason = "a tick is 200 ms")]
        let per_ms = step / DEFAULT_TICK_DT_MS as f64;
        let stand = core.stand_drains[&robot];
        assert!(
            (stand / per_ms - 1.0).abs() < 0.05,
            "standing {stand} against {per_ms}"
        );
        let fell: Vec<_> = events
            .iter()
            .filter(|e| {
                matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. } if alarm_code == SOC_FELL_CODE)
            })
            .collect();
        assert_eq!(fell.len(), 1, "noted once: {fell:?}");
    }

    /// A robot left standing at a charger once its charge cycle is over is on
    /// the charger still: a correction of its charge there is no fall off the
    /// charger, and its reading starts again without one noted.
    #[test]
    fn a_fall_of_charge_at_a_charger_after_its_cycle_is_not_noted_off_it() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let mut events = Vec::new();
        for soc in [0.98, 0.98, 0.98, 0.80, 0.80] {
            core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, soc, vec![])]);
            core.finish_tick();
            events.extend(core.take_events());
        }
        assert!(
            !core.charge_assignments.contains_key(&robot),
            "no charge cycle"
        );
        let fell: Vec<_> = events
            .iter()
            .filter(|e| {
                matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. } if alarm_code == SOC_FELL_CODE)
            })
            .collect();
        assert!(fell.is_empty(), "not off the charger: {fell:?}");
    }

    /// A robot that reports less often than the fleet ticks is read as
    /// driving for all the time it drove: between its reports its position
    /// stands still in the fleet's view, which is not the robot standing.
    #[test]
    fn a_robot_reporting_slower_than_the_tick_is_read_as_driving() {
        let window = DRAIN_READ_AFTER_MS / DEFAULT_TICK_DT_MS;
        let drive_step = 0.000_02;
        for every in [1_u64, 2, 5] {
            let robot = Uuid::new_v4();
            let mut core = charge_core();
            let mut heard = charge_input(robot, 0.0, 0.0, true, 0.8, vec![]);
            for i in 0..=window + 1 {
                if i % every == 0 {
                    // 1 m/s, back and forth along the line.
                    #[allow(clippy::cast_precision_loss, reason = "a few hundred ticks")]
                    let (x, soc) = ((i % 100) as f64 * 0.2, 0.8 - i as f64 * drive_step);
                    heard = charge_input(robot, x, 0.0, true, soc, vec![]);
                    heard.handover.heard_wall_ms = Some(i64::try_from(i).expect("ticks"));
                }
                core.begin_tick(std::slice::from_ref(&heard));
                core.finish_tick();
            }
            #[allow(clippy::cast_precision_loss, reason = "a tick is 200 ms")]
            let per_ms = drive_step / DEFAULT_TICK_DT_MS as f64;
            let drive = core.drive_drains.get(&robot).copied();
            assert!(
                drive.is_some_and(|d| (d / per_ms - 1.0).abs() < 0.1),
                "a report every {every} ticks: {drive:?} against {per_ms}"
            );
        }
    }

    /// A robot that stood long before it set off for its charger is judged by
    /// what it drains driving: by what it drained standing it would reach the
    /// charger with plenty to spare.
    #[test]
    fn a_robot_on_its_way_to_charge_is_judged_by_what_it_drains_driving() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.finish_tick();
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::EnRoute;
        core.drain_rates.insert(robot, 0.000_000_1);
        core.stand_drains.insert(robot, 0.000_000_1);
        let on_its_way = charge_input(robot, 0.0, 0.0, false, 0.2, vec![]);
        core.begin_tick(std::slice::from_ref(&on_its_way));
        core.finish_tick();
        assert!(
            standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_none(),
            "by its standing drain"
        );

        // 1 % a second driving: the 20 m to the charger cost more than it holds.
        core.drive_drains.insert(robot, 0.000_01);
        for _ in 0..=(TRIP_CHECK_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&on_its_way));
            core.finish_tick();
        }
        let alarm = standing(&core, CHARGE_TRIP_LATE_CODE, robot).expect("raised");
        assert_eq!(alarm.params["reason"], "short");
        assert_eq!(alarm.params["drain_pct_h"], "3600");
    }

    /// [`charge_core`] with `robot` on its way to its charger, and the input it
    /// reports there and the time (s) its route takes.
    pub(super) fn en_route_to_dock() -> (Uuid, FleetCore, RobotInput, f64) {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.finish_tick();
        let cycle = core
            .charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle");
        cycle.stage = ChargeStage::EnRoute;
        let dock = cycle.dock_node.clone().expect("a dock node");
        let on_its_way = charge_input(robot, 0.0, 0.0, false, 0.2, vec![]);
        let eta = core.time_to(&on_its_way, &dock).expect("a way");
        (robot, core, on_its_way, eta)
    }

    /// A robot on its way to charge is judged by the time its route takes to
    /// drive. What congestion adds to a route, such as the charge a robot
    /// docked beside the way has still to go, steers the choice of route and is
    /// no time the trip is sure to take: read as driven, it raised the alarm on
    /// robots a minute from their charger.
    #[test]
    fn a_trip_is_judged_by_its_drive_not_by_what_congestion_adds() {
        let (robot, mut core, on_its_way, eta) = en_route_to_dock();
        let dock = core.charge_assignments[&robot]
            .dock_node
            .clone()
            .expect("a dock node");
        // The drive costs two hundredths of the eight the robot has to spare.
        core.drive_drains.insert(robot, 0.02 / (eta * 1000.0));
        core.stand_drains.insert(robot, 0.000_000_1);
        // A reading taken now stands for the ticks judged here.
        core.weigh_the_way(std::slice::from_ref(&on_its_way));
        let world = core.world.as_mut().expect("a world");
        world.costing.busy = std::sync::Arc::new(congestion::Busyness {
            ms: probe_orchestration::Busy::default(),
            seconds: probe_world::Congestion {
                nodes: std::collections::HashMap::from([(dock.clone(), 900.0)]),
                links: std::collections::HashMap::new(),
            },
        });
        assert!(
            core.time_to(&on_its_way, &dock)
                .is_some_and(|weighed| weighed > eta + 800.0),
            "the route to the dock is weighed with the charge left beside it"
        );
        // One judgement, under the reading put in.
        core.begin_tick(std::slice::from_ref(&on_its_way));
        core.finish_tick();
        assert!(
            core.charge_assignments[&robot].trip.checked_ms.is_some(),
            "the trip was judged"
        );
        assert!(
            standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_none(),
            "the drive leaves plenty to spare: {:?}",
            standing(&core, CHARGE_TRIP_LATE_CODE, robot).map(|a| &a.params)
        );
    }

    /// A short trip's alarm clears only once the robot is taken to arrive with
    /// [`TRIP_ARRIVE_CLEAR_SOC`] or more: an estimate hovering at
    /// [`TRIP_ARRIVE_FLOOR_SOC`] does not raise and clear it judgement after
    /// judgement.
    #[test]
    fn a_short_trips_alarm_clears_only_clear_of_the_floor() {
        let (robot, mut core, on_its_way, eta) = en_route_to_dock();
        // The route costs five hundredths; the slack stands at a trickle.
        let mut judged_at = |soc: f64| {
            core.drive_drains.insert(robot, 0.05 / (eta * 1000.0));
            core.stand_drains.insert(robot, 0.000_000_1);
            let input = RobotInput {
                battery: soc,
                ..on_its_way.clone()
            };
            for _ in 0..=(TRIP_CHECK_MS / DEFAULT_TICK_DT_MS) {
                core.begin_tick(std::slice::from_ref(&input));
                core.finish_tick();
            }
            standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_some()
        };
        assert!(judged_at(0.165), "below the floor");
        assert!(judged_at(0.18), "above the floor, short of clearing it");
        assert!(!judged_at(0.195), "clear of it");
        assert!(!judged_at(0.18), "above the floor once clear");
    }

    /// Whether a robot on its way to its charger, with four hundredths to
    /// spare at its cruise, slack included, stands [`CHARGE_TRIP_LATE_CODE`]
    /// as it reports `top`: its share of the cruise, and whether it is held
    /// down for the robot's warning fields.
    pub(super) fn late_reporting(top: Option<(f64, bool)>) -> bool {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.finish_tick();
        let cycle = core
            .charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle");
        cycle.stage = ChargeStage::EnRoute;
        let dock = cycle.dock_node.clone().expect("a dock node");
        let mut on_its_way = charge_input(robot, 0.0, 0.0, false, 0.2, vec![]);
        let eta = core.time_to(&on_its_way, &dock).expect("a way");
        let cruise = core
            .world
            .as_ref()
            .expect("a world")
            .travel(&Reach::of(&on_its_way))
            .cruise_mps;
        if let Some((share, passing)) = top {
            on_its_way.drive.top = Some(cruise * share);
            on_its_way.drive.top_passing = passing;
        }
        core.drive_drains
            .insert(robot, 0.04 / (eta * 1000.0 * TRIP_SLACK));
        core.begin_tick(std::slice::from_ref(&on_its_way));
        core.finish_tick();
        standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_some()
    }

    /// A top speed held down so the robot still stops inside its warning
    /// fields lifts as they clear: the trip is judged at the cruise, and the
    /// alarm does not stand on the slowdown of a moment.
    #[test]
    fn a_robot_slowed_for_its_warning_fields_is_judged_at_its_cruise() {
        assert!(!late_reporting(Some((0.25, true))));
    }

    /// A robot that would reach its charger below [`TRIP_ARRIVE_FLOOR_SOC`]
    /// at the rate it drains stands [`CHARGE_TRIP_LATE_CODE`] and keeps its
    /// charger, with no sooner one free; the alarm clears once it arrives.
    #[test]
    fn a_robot_that_would_reach_its_charger_too_low_stands_trip_late_until_it_arrives() {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let d = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        let nav = d.dispatches[0].task_uuid;
        core.finish_tick();
        // 1 % a second: the 20 m to the charger cost more than it holds.
        core.drain_rates.insert(robot, 0.000_01);
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::EnRoute;
        let d = core.begin_tick(&[charge_input(robot, 0.0, 0.0, false, 0.2, vec![])]);
        core.finish_tick();
        assert!(d.interrupts.is_empty(), "{:?}", d.interrupts);
        let alarm = standing(&core, CHARGE_TRIP_LATE_CODE, robot).expect("raised");
        assert_eq!(alarm.params["reason"], "short");
        assert_eq!(alarm.params["charger"], "dock");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(core.charge_assignments[&robot].stage, ChargeStage::EnRoute);

        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: nav,
        };
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.15, vec![arrived])]);
        core.finish_tick();
        assert!(
            standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_none(),
            "arrived"
        );
    }

    /// A robot sent round to its charger is judged by the way round it drives,
    /// not by the straight way it was kept off: A (0, 0) to the charger at D
    /// (20, 0) is 20 m straight and 220 m round by U (0, 100) and V (20, 100).
    /// What it drains is enough for the straight way and short of the way round.
    #[test]
    fn a_trip_sent_round_is_judged_by_the_way_it_drives() {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("D", 20.0, 0.0),
            node("U", 0.0, 100.0),
            node("V", 20.0, 100.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[
                two_way("AD", "A", "D"),
                two_way("AU", "A", "U"),
                two_way("UV", "U", "V"),
                two_way("VD", "V", "D"),
            ]
            .concat(),
        );
        let late = |round: bool| {
            let robot = Uuid::new_v4();
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph.clone(), vec![])
            .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
            .with_energy_policy(0.3, 0.9);
            core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
            core.finish_tick();
            assert_eq!(
                core.routes.get(&robot).map(Vec::as_slice),
                Some(["A".to_owned(), "D".to_owned()].as_slice()),
                "sent the straight way"
            );
            if round {
                core.routes
                    .insert(robot, ["A", "U", "V", "D"].map(str::to_owned).to_vec());
            }
            core.charge_assignments
                .get_mut(&robot)
                .expect("a charge cycle")
                .stage = ChargeStage::EnRoute;
            let on_its_way = charge_input(robot, 0.0, 0.0, false, 0.2, vec![]);
            let straight = core.drive_time_to(&on_its_way, "D").expect("a way");
            // The straight way costs 0.04 with its slack for traffic: 0.16 left.
            core.drive_drains
                .insert(robot, 0.04 / (straight * 1000.0 * TRIP_SLACK));
            core.begin_tick(std::slice::from_ref(&on_its_way));
            core.finish_tick();
            standing(&core, CHARGE_TRIP_LATE_CODE, robot)
                .is_some_and(|alarm| alarm.params["reason"] == "short")
        };
        assert!(!late(false), "the straight way");
        assert!(late(true), "the way round");
    }

    /// A long line, A (0) – M (100) – B (400), with the charger `near` at A
    /// and `far` at B.
    fn trip_core() -> FleetCore {
        trip_core_to(400.0)
    }

    /// [`trip_core`] with B, and the charger `far`, at `b_x`.
    fn trip_core_to(b_x: f64) -> FleetCore {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 100.0, 0.0),
            node("B", b_x, 0.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[two_way("AM", "A", "M"), two_way("MB", "M", "B")].concat(),
        );
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![])
        .with_charger(Box::new(StubCharger::new("near", (0.0, 0.0), 7_000.0)))
        .with_charger(Box::new(StubCharger::new("far", (b_x, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9)
    }

    /// A robot on its way to charge that gets no closer for
    /// [`TRIP_STALL_MS`] gives its charger up for a free one it reaches
    /// clearly sooner: the drive is cancelled, its answer ends the cycle with
    /// no wait, and the next cycle goes to the sooner charger.
    #[test]
    fn a_stalled_trip_to_charge_moves_to_a_charger_reached_sooner() {
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = trip_core();
        let d = core.begin_tick(&[
            charge_input(robot, 90.0, 0.0, true, 0.25, vec![]),
            charge_input(other, 0.0, 0.0, true, 0.8, vec![]),
        ]);
        core.finish_tick();
        let to = d
            .dispatches
            .iter()
            .find(|i| i.robot_id == robot)
            .and_then(|i| i.spec.target.as_ref().map(TaskBinding::place));
        assert_eq!(to, Some("B"), "the near charger is kept by the other robot");
        let nav = core.charge_assignments[&robot].nav_task;
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::EnRoute;

        let ticks = usize::try_from((TRIP_STALL_MS + 2 * TRIP_CHECK_MS) / DEFAULT_TICK_DT_MS)
            .expect("ticks");
        let mut cancelled = false;
        for _ in 0..ticks {
            let d = core.begin_tick(&[
                charge_input(robot, 90.0, 0.0, false, 0.25, vec![]),
                charge_input(other, 200.0, 0.0, true, 0.8, vec![]),
            ]);
            core.finish_tick();
            cancelled |= d.interrupts.iter().any(|i| {
                i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: nav }
            });
            if cancelled {
                break;
            }
        }
        assert!(cancelled, "the stalled drive is cancelled");
        assert_eq!(
            core.charge_assignments[&robot].stage,
            ChargeStage::Releasing
        );

        let answered = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: nav,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let d = core.begin_tick(&[
            charge_input(robot, 90.0, 0.0, true, 0.25, vec![answered]),
            charge_input(other, 200.0, 0.0, true, 0.8, vec![]),
        ]);
        assert!(!core.failed_charges.contains_key(&robot), "no wait");
        let to = d
            .dispatches
            .iter()
            .find(|i| i.robot_id == robot)
            .and_then(|i| i.spec.target.as_ref().map(TaskBinding::place));
        assert_eq!(to, Some("A"), "{:?}", d.dispatches);
    }

    /// A robot at [`CHARGE_HELD_DANGER_SOC`] or below with no charger free
    /// takes the charger of a robot still on its way to it that holds
    /// [`HANDOVER_MARGIN_SOC`] more; that robot queues again with no wait.
    /// Without that margin nothing is handed over.
    #[test]
    fn a_robot_low_on_charge_takes_the_charger_of_one_with_charge_to_spare() {
        let run = |giver_soc: f64| {
            let (giver, taker) = (Uuid::new_v4(), Uuid::new_v4());
            let mut core = charge_core();
            core.begin_tick(&[charge_input(giver, 0.0, 0.0, true, giver_soc, vec![])]);
            core.finish_tick();
            let nav = core.charge_assignments[&giver].nav_task;
            core.charge_assignments
                .get_mut(&giver)
                .expect("a charge cycle")
                .stage = ChargeStage::EnRoute;
            let d = core.begin_tick(&[
                charge_input(giver, 0.0, 0.0, false, giver_soc, vec![]),
                charge_input(taker, 10.0, 0.0, true, 0.1, vec![]),
            ]);
            core.finish_tick();
            let handed_over = d.interrupts.iter().any(|i| {
                i.robot_id == giver && i.interrupt == Interrupt::CancelTask { task_id: nav }
            });
            if !handed_over {
                return (false, None);
            }
            let answered = RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: giver,
                task_id: nav,
                error: probe_fleet_interface::CANCELLED.to_owned(),
                handshake: None,
                attempt: 0,
            };
            let d = core.begin_tick(&[
                charge_input(giver, 0.0, 0.0, true, giver_soc, vec![answered]),
                charge_input(taker, 10.0, 0.0, true, 0.1, vec![]),
            ]);
            assert!(!core.failed_charges.contains_key(&giver), "no wait");
            let sent: Vec<Uuid> = d.dispatches.iter().map(|i| i.robot_id).collect();
            (true, Some(sent == [taker]))
        };
        assert_eq!(run(0.28), (true, Some(true)));
        assert_eq!(run(0.18), (false, None), "too little to spare");
    }

    /// A robot short of charge already on its way to a charger takes another
    /// robot's only when it reaches that one clearly sooner, as a late robot
    /// switches chargers: a few seconds gained would pass it from charger to
    /// charger while its battery runs down.
    #[test]
    fn a_robot_on_a_late_trip_takes_a_charger_only_when_clearly_sooner() {
        let run = |b_x: f64| {
            let (giver, taker) = (Uuid::new_v4(), Uuid::new_v4());
            // At M, facing neither way: either trip starts with the same turn.
            let taker_at = |available: bool| RobotInput {
                theta: std::f64::consts::FRAC_PI_2,
                ..charge_input(taker, 100.0, 0.0, available, 0.14, vec![])
            };
            let giver_at = |available: bool| RobotInput {
                theta: std::f64::consts::PI,
                ..charge_input(giver, 50.0, 0.0, available, 0.28, vec![])
            };
            let mut core = trip_core_to(b_x);
            core.begin_tick(&[giver_at(true)]);
            core.finish_tick();
            core.begin_tick(&[giver_at(false), taker_at(true)]);
            core.finish_tick();
            assert_eq!(core.charge_assignments[&giver].charger.0, "near");
            assert_eq!(core.charge_assignments[&taker].charger.0, "far");
            let nav = core.charge_assignments[&giver].nav_task;
            for robot in [giver, taker] {
                core.charge_assignments
                    .get_mut(&robot)
                    .expect("a charge cycle")
                    .stage = ChargeStage::EnRoute;
            }
            // 1 % a second: every trip it could make is short.
            core.drain_rates.insert(taker, 0.000_01);
            let d = core.begin_tick(&[giver_at(false), taker_at(false)]);
            core.finish_tick();
            d.interrupts.iter().any(|i| {
                i.robot_id == giver && i.interrupt == Interrupt::CancelTask { task_id: nav }
            })
        };
        assert!(run(400.0), "A 100 m off against B 300 m: handed over");
        assert!(!run(220.0), "A 100 m off against B 120 m: kept");
    }

    /// A late trip on [`trip_core_to`]: the robot it judges, its inputs for
    /// the tick that judges it, and the drive whose cancel says it gave a
    /// charger up.
    struct LateTrip {
        core: FleetCore,
        judged: RobotInput,
        inputs: Vec<RobotInput>,
        nav: Uuid,
        giver: Uuid,
    }

    /// The far end of [`trip_core_to`] for `scene` where the judged robot
    /// gains three quarters of [`TRIP_SWITCH_GAIN_S`] reaching A instead of B
    /// at the cruise, A within [`TRIP_SWITCH_SHARE`] of B: short of the
    /// switch, and past it at half the cruise.
    fn gain_short_of_the_switch(scene: &impl Fn(f64) -> LateTrip) -> f64 {
        (120..1_000)
            .map(f64::from)
            .find(|b_x| {
                let trip = scene(*b_x);
                let time = |node: &str| trip.core.time_to(&trip.judged, node);
                let (Some(a), Some(b)) = (time("A"), time("B")) else {
                    return false;
                };
                b - a >= TRIP_SWITCH_GAIN_S * 0.75
                    && b - a < TRIP_SWITCH_GAIN_S
                    && a <= b * TRIP_SWITCH_SHARE
            })
            .expect("a far end short of the switch")
    }

    /// Whether the judged robot of `scene`, reporting a top that lasts its
    /// way at `share` of its cruise, gives a charger up for a sooner one.
    fn switches_at(scene: &impl Fn(f64) -> LateTrip, b_x: f64, share: f64) -> bool {
        let LateTrip {
            mut core,
            mut judged,
            mut inputs,
            nav,
            giver,
        } = scene(b_x);
        let cruise = core
            .world
            .as_ref()
            .expect("a world")
            .travel(&Reach::of(&judged))
            .cruise_mps;
        judged.drive.top = Some(cruise * share);
        inputs.push(judged);
        let d = core.begin_tick(&inputs);
        core.finish_tick();
        d.interrupts
            .iter()
            .any(|i| i.robot_id == giver && i.interrupt == Interrupt::CancelTask { task_id: nav })
    }

    /// A robot held to half its cruise by its battery gains twice the time
    /// by a nearer charger: what is clearly sooner is judged by the time it
    /// really takes, when it switches chargers on a late trip.
    #[test]
    fn a_slowed_robot_on_a_late_trip_switches_by_the_time_it_takes() {
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let scene = |b_x: f64| {
            let robot_at =
                |available: bool| charge_input(robot, 90.0, 0.0, available, 0.25, vec![]);
            let mut core = trip_core_to(b_x);
            core.begin_tick(&[
                robot_at(true),
                charge_input(other, 0.0, 0.0, true, 0.8, vec![]),
            ]);
            core.finish_tick();
            assert_eq!(core.charge_assignments[&robot].charger.0, "far");
            let nav = core.charge_assignments[&robot].nav_task;
            core.charge_assignments
                .get_mut(&robot)
                .expect("a charge cycle")
                .stage = ChargeStage::EnRoute;
            // 1 % a second: every trip it could make is short.
            core.drain_rates.insert(robot, 0.000_01);
            LateTrip {
                core,
                judged: robot_at(false),
                inputs: vec![charge_input(other, b_x + 100.0, 0.0, true, 0.8, vec![])],
                nav,
                giver: robot,
            }
        };
        let b_x = gain_short_of_the_switch(&scene);
        assert!(
            !switches_at(&scene, b_x, 1.0),
            "at its cruise the gain is short"
        );
        assert!(
            switches_at(&scene, b_x, 0.5),
            "at half of it the gain is twice that"
        );
    }

    /// As [`a_slowed_robot_on_a_late_trip_switches_by_the_time_it_takes`],
    /// when a robot short of charge takes another robot's charger.
    #[test]
    fn a_slowed_robot_on_a_late_trip_takes_a_charger_by_the_time_it_takes() {
        let (giver, taker) = (Uuid::new_v4(), Uuid::new_v4());
        let scene = |b_x: f64| {
            let taker_at = |available: bool| RobotInput {
                theta: std::f64::consts::FRAC_PI_2,
                ..charge_input(taker, 100.0, 0.0, available, 0.14, vec![])
            };
            let giver_at = |available: bool| RobotInput {
                theta: std::f64::consts::PI,
                ..charge_input(giver, 50.0, 0.0, available, 0.28, vec![])
            };
            let mut core = trip_core_to(b_x);
            core.begin_tick(&[giver_at(true)]);
            core.finish_tick();
            core.begin_tick(&[giver_at(false), taker_at(true)]);
            core.finish_tick();
            assert_eq!(core.charge_assignments[&taker].charger.0, "far");
            let nav = core.charge_assignments[&giver].nav_task;
            for robot in [giver, taker] {
                core.charge_assignments
                    .get_mut(&robot)
                    .expect("a charge cycle")
                    .stage = ChargeStage::EnRoute;
            }
            core.drain_rates.insert(taker, 0.000_01);
            LateTrip {
                core,
                judged: taker_at(false),
                inputs: vec![giver_at(false)],
                nav,
                giver,
            }
        };
        let b_x = gain_short_of_the_switch(&scene);
        assert!(
            !switches_at(&scene, b_x, 1.0),
            "at its cruise the gain is short"
        );
        assert!(
            switches_at(&scene, b_x, 0.5),
            "at half of it the gain is twice that"
        );
    }

    /// A charger handed to a robot that, once freed, it cannot start at — a
    /// robot standing on it — does not keep that robot from another free one.
    #[test]
    fn a_handed_charger_that_cannot_be_started_at_leaves_the_robot_free_to_take_another() {
        let (taker, standing) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = trip_core();
        core.handed.insert(taker, (ChargerId("near".to_owned()), 0));
        let d = core.begin_tick(&[
            charge_input(taker, 100.0, 0.0, true, 0.1, vec![]),
            charge_input(standing, 0.0, 0.0, true, 0.8, vec![]),
        ]);
        core.finish_tick();
        let to = d
            .dispatches
            .iter()
            .find(|i| i.robot_id == taker)
            .and_then(|i| i.spec.target.as_ref().map(TaskBinding::place));
        assert_eq!(to, Some("B"), "{:?}", d.dispatches);
        assert!(core.handed.is_empty());
    }

    /// A robot that needs charging, on its way to a wait node, is called back
    /// once a charger is free for it: the wait move would keep it from its
    /// charge cycle until it ends.
    #[test]
    fn a_robot_that_needs_charging_is_called_back_from_its_wait_move() {
        let robot = Uuid::new_v4();
        let mut core = trip_core();
        let task = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task,
                node: "B".to_owned(),
                accepted: true,
                keeps_off_ends: false,
            },
        );
        let d = core.begin_tick(&[charge_input(robot, 100.0, 0.0, false, 0.2, vec![])]);
        core.finish_tick();
        assert!(
            d.interrupts
                .iter()
                .any(|i| i.robot_id == robot
                    && i.interrupt == Interrupt::CancelTask { task_id: task }),
            "{:?}",
            d.interrupts
        );
        assert!(
            !core.charge_assignments.contains_key(&robot),
            "once its move ends"
        );
    }

    /// A robot that needs charging and has had no charge cycle for
    /// [`CHARGE_WAITING_AFTER_MS`], every charger it fits taken, stands
    /// [`CHARGE_WAITING_CODE`] until it is sent to one; a charger handed to it
    /// is held no longer than [`HANDED_HOLD_MS`].
    #[test]
    fn a_robot_that_needs_charging_with_no_charge_cycle_stands_charge_waiting() {
        let (robot, at_near, at_far) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut core = trip_core();
        core.handed.insert(robot, (ChargerId("near".to_owned()), 0));
        let ticks = usize::try_from(CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks");
        let robots = |far_taken: bool| {
            vec![
                charge_input(robot, 100.0, 0.0, true, 0.1, vec![]),
                charge_input(at_near, 0.0, 0.0, true, 0.8, vec![]),
                charge_input(
                    at_far,
                    if far_taken { 400.0 } else { 160.0 },
                    0.0,
                    true,
                    0.8,
                    vec![],
                ),
            ]
        };
        for _ in 0..ticks - 1 {
            core.begin_tick(&robots(true));
            core.finish_tick();
        }
        assert!(
            standing(&core, CHARGE_WAITING_CODE, robot).is_none(),
            "not yet"
        );
        for _ in 0..2 {
            core.begin_tick(&robots(true));
            core.finish_tick();
        }
        let alarm = standing(&core, CHARGE_WAITING_CODE, robot).expect("raised");
        assert_eq!(alarm.params["variant"], "no_free_charger");
        assert_eq!(alarm.grade, AlarmGrade::Danger);
        assert!(core.handed.is_empty(), "held no longer");

        core.begin_tick(&robots(false));
        core.finish_tick();
        assert!(core.charge_assignments.contains_key(&robot));
        assert!(
            standing(&core, CHARGE_WAITING_CODE, robot).is_none(),
            "sent to charge"
        );
    }

    /// A robot that drops below the charge threshold part-way through its work
    /// stands no [`CHARGE_WAITING_CODE`], though every charger is free: it
    /// takes no new work and is sent to charge once this work ends, so a
    /// charger is not what it waits for.
    #[test]
    fn a_robot_that_needs_charging_on_its_work_stands_no_charge_waiting() {
        let robot = Uuid::new_v4();
        let mut core = trip_core();
        let mission = MissionId::from_uuid(Uuid::new_v4());
        core.mission_robot.insert(mission, robot);
        let ticks = usize::try_from(CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks");
        for _ in 0..ticks + 2 {
            core.begin_tick(&[charge_input(robot, 100.0, 0.0, false, 0.1, vec![])]);
            core.finish_tick();
        }
        assert!(
            core.mission_robot.contains_key(&mission),
            "still on its work"
        );
        assert!(
            standing(&core, CHARGE_WAITING_CODE, robot).is_none(),
            "on its work"
        );

        core.mission_robot.remove(&mission);
        core.begin_tick(&[charge_input(robot, 100.0, 0.0, true, 0.1, vec![])]);
        core.finish_tick();
        assert!(
            core.charge_assignments.contains_key(&robot),
            "sent to charge once its work ends"
        );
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
        let cases = vec![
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

    /// A robot rebooted on its way to charge comes back without the drive:
    /// the fleet does not keep the charger for a drive no robot runs. The lost
    /// drive is let go and the robot, still low, is sent to charge afresh.
    #[test]
    fn a_robot_rebooted_on_its_way_to_charge_is_sent_again() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let low = |available: bool| {
            let mut input = charge_input(robot, 0.0, 0.0, available, 0.2, vec![]);
            input.capabilities.add(capability::FULL_FIDELITY_STATE);
            input
        };
        let d1 = core.begin_tick(&[on_boot(low(true), "b1", Some("b1"))]);
        assert_eq!(d1.dispatches.len(), 1);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, robot);
        core.finish_tick();

        let mut back = on_boot(low(false), "b2", None);
        back.reported_task = Some(nav_task);
        back.reported_executing = None;
        let mut released = Vec::new();
        let mut sent = Vec::new();
        for _ in 0..5 {
            let decision = core.begin_tick(std::slice::from_ref(&back));
            released.extend(decision.released);
            sent.extend(decision.dispatches.into_iter().map(|d| d.task_uuid));
            core.finish_tick();
            if !released.is_empty() {
                back.reported_task = None;
                back.available = true;
            }
        }
        assert_eq!(
            released,
            vec![(robot, nav_task)],
            "the lost drive is let go"
        );
        assert!(
            sent.iter().any(|task| *task != nav_task),
            "the robot is sent to charge again"
        );
    }

    /// A robot rebooted on its charger comes back without the charge: the
    /// charger is told to stand idle first, and the cycle ends, to start
    /// afresh from where the robot stands.
    #[test]
    fn a_robot_rebooted_on_its_charger_has_the_charger_stood_down_first() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let at = |x: f64, available: bool, events: Vec<RobotTaskEvent>| {
            let mut input = charge_input(robot, x, 0.0, available, 0.2, events);
            input.capabilities.add(capability::FULL_FIDELITY_STATE);
            on_boot(input, "b1", Some("b1"))
        };
        let d1 = core.begin_tick(&[at(0.0, true, vec![])]);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, robot);
        core.finish_tick();
        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: nav_task,
        };
        let d2 = core.begin_tick(&[at(20.0, true, vec![arrived])]);
        let charge_task = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(charge_task, robot);
        core.finish_tick();
        let mut on_it = at(20.0, false, vec![]);
        on_it.reported_executing = Some(charge_task);
        on_it.reported_task = Some(charge_task);
        core.begin_tick(std::slice::from_ref(&on_it));
        core.finish_tick();
        assert_eq!(dock_status(&core), ChargerStatus::Charging);

        let mut back = on_boot(on_it, "b2", None);
        back.reported_executing = None;
        let decision = core.begin_tick(std::slice::from_ref(&back));
        core.finish_tick();
        assert_ne!(
            dock_status(&core),
            ChargerStatus::Charging,
            "the charger is stood down"
        );
        let next = core.begin_tick(std::slice::from_ref(&back));
        core.finish_tick();
        assert!(
            decision.released.contains(&(robot, charge_task))
                || next.released.contains(&(robot, charge_task)),
            "the lost charge is let go"
        );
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
    pub(super) fn wait_core() -> FleetCore {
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

    /// A second copy of the completion that ended the fleet's own move (MQTT
    /// delivers at least once) is left: it surfaces as no mission task event.
    #[test]
    fn a_late_copy_of_a_finished_wait_moves_completion_is_no_mission_event() {
        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        let drive = d.dispatches[0].task_uuid;
        core.confirm_dispatch(drive, robot);
        core.finish_tick();
        let arrived = || RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: drive,
        };
        core.begin_tick(&[charge_input(robot, 10.0, 0.0, true, 0.95, vec![arrived()])]);
        core.finish_tick();
        core.take_events();

        core.begin_tick(&[charge_input(robot, 10.0, 0.0, true, 0.95, vec![arrived()])]);
        core.finish_tick();
        let task = drive.to_string();
        assert!(
            !core.take_events().iter().any(|e| matches!(
                e,
                ProbeEvent::TaskCompleted { task_id, .. } if *task_id == task
            )),
            "the copy is left"
        );
    }

    /// Whether a robot stands on a charger is read on the world and the
    /// chargers in force, whichever came first and whatever replaced them,
    /// the reserved world lent for an order included.
    #[test]
    fn a_robot_is_read_on_a_charger_by_the_world_and_chargers_in_force() {
        let (graph, zones) = line_world();
        // 0.6 m off node B: on the charger by the world's node B, not within
        // CHARGER_STAND_M of the charger's own place.
        let off_b = || Box::new(StubCharger::new("off-b", (19.4, 0.0), 7_000.0));
        let at = |x: f64| charge_input(Uuid::new_v4(), x, 0.0, true, 0.95, vec![]);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_charger(off_b());
        assert!(
            !core.on_a_charger(&at(20.0)),
            "no world: by the charger's place"
        );
        core.set_world(graph.clone(), zones.clone());
        assert!(core.on_a_charger(&at(20.0)), "a world: by its node");

        core.replace_chargers(vec![Box::new(StubCharger::new("a", (0.0, 0.0), 7_000.0))]);
        assert!(!core.on_a_charger(&at(20.0)), "the charger off B is gone");
        assert!(core.on_a_charger(&at(0.0)), "the new one at A counts");

        core.register_charger(off_b());
        assert!(core.on_a_charger(&at(20.0)), "the charger added counts");

        // The reserved world puts B at 30 m: the charger off B stands on M.
        let moved = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("M", 19.0, 0.0),
                node("B", 30.0, 0.0),
            ],
            &[two_way("AM", "A", "M"), two_way("MB", "M", "B")].concat(),
        );
        core.reserve_world(WorldParts {
            graph: moved.clone(),
            zones,
            ports: Vec::new(),
            equipments: Vec::new(),
            protocols: Vec::new(),
            map: String::new(),
            planner: Box::new(AstarRouter::new(moved)),
            chargers: vec![off_b()],
        });
        assert!(core.swap_in_reserved_world(), "lent for an order");
        assert!(core.on_a_charger(&at(19.0)), "lent: on M");
        assert!(core.swap_in_reserved_world(), "given back");
        assert!(core.on_a_charger(&at(20.0)), "given back: on B");
        assert!(
            !core.on_a_charger(&at(19.0)),
            "given back: M is no charger's"
        );

        assert!(core.try_swap_world(&[]), "swapped in");
        assert!(core.on_a_charger(&at(19.0)), "swapped in: on M");
        assert!(
            !core.on_a_charger(&at(0.0)),
            "swapped in: the charger at A is gone"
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

    /// Work naming a robot on its way to a wait node calls that robot back as
    /// any work calls one, though an idle robot beside it could drive there:
    /// the move is cancelled, and the work goes to it once it has let it go.
    #[test]
    fn work_naming_a_robot_on_its_way_to_a_wait_node_calls_it_back() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let at = |x: f64, available: bool, events: Vec<RobotTaskEvent>| {
            with_serial(
                charge_input(robot, x, 0.0, available, 0.95, events),
                "AMR-7",
            )
        };
        let d = core.begin_tick(&[at(20.0, true, vec![])]);
        let wait = d.dispatches[0].task_uuid;
        core.confirm_dispatch(wait, robot);
        let driving = at(15.0, false, vec![]);

        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-PIN",
            OrderIntent::Move {
                destination: "A".to_owned(),
                robot: Some("AMR-7".to_owned()),
            },
        ));
        let d = core.begin_tick(std::slice::from_ref(&driving));
        assert!(
            sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
            "{:?}",
            d.interrupts
        );
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);

        let let_go = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: wait,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let d = core.begin_tick(&[at(15.0, true, vec![let_go])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, robot);
        assert_eq!(
            d.dispatches[0].spec.target.as_ref().map(TaskBinding::place),
            Some("A")
        );
    }

    /// A robot on its way to a wait node that could set off by no node from
    /// where it stands is not called back for work: halfway along a link,
    /// facing across it, it cannot leave the link without turning, so stopped
    /// there it could take none. It drives on to the wait node.
    #[test]
    fn a_robot_that_could_set_off_by_no_node_is_not_called_back() {
        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        let wait = d.dispatches[0].task_uuid;
        core.confirm_dispatch(wait, robot);
        let (mission, _) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();
        let mut across = charge_input(robot, 15.0, 0.0, false, 0.95, vec![]);
        across.theta = std::f64::consts::FRAC_PI_2;
        let d = core.begin_tick(std::slice::from_ref(&across));
        assert!(
            !sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
            "{:?}",
            d.interrupts
        );
    }

    /// A robot on its way to a wait node that is turning on the spot at a node,
    /// facing along none of its links, is not called back for work until it
    /// faces one: stopped mid-turn, its pose may have drifted off the node,
    /// facing no link, where it can set off for nothing.
    #[test]
    fn a_robot_turning_on_a_node_is_called_back_once_it_faces_a_link() {
        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        let wait = d.dispatches[0].task_uuid;
        core.confirm_dispatch(wait, robot);
        let (mission, _) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();
        let mut turning = charge_input(robot, 10.0, 0.0, false, 0.95, vec![]);
        turning.theta = 2.0;
        let world = core.world.as_ref().expect("a world");
        assert!(world.turning_on_a_node(&turning));
        assert!(!world.starts(&turning).is_empty(), "it could set off now");
        let d = core.begin_tick(std::slice::from_ref(&turning));
        assert!(
            !sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
            "{:?}",
            d.interrupts
        );
        let mut facing = turning;
        facing.theta = std::f64::consts::PI;
        let d = core.begin_tick(std::slice::from_ref(&facing));
        assert!(
            sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
            "{:?}",
            d.interrupts
        );
    }

    /// Each tick the drive shadow reads where each robot is: one driving by
    /// releases on a link has its body there, the way it was let on to the end
    /// of its release, and a shadow as far as it covers before it stands; one
    /// standing at a node has no body on a link. See ADR-103.
    #[test]
    fn each_tick_the_drive_shadow_reads_where_the_robots_are() {
        use crate::drive_shadow::{DriveNow, Place};
        let nodes: Vec<RouteNode> = (0..7)
            .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
            .collect();
        let links: Vec<RouteLink> = (0..6)
            .flat_map(|i| two_way(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
            .collect();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let wait = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task: wait,
                node: "N6".to_owned(),
                accepted: true,
                keeps_off_ends: false,
            },
        );
        let route: Vec<String> = (0..7).map(|i| format!("N{i}")).collect();
        core.take_route(robot, wait, route, (0.0, 0.0));
        core.releases.insert(
            robot,
            RouteRelease {
                task: wait,
                attempt: 0,
                until: 3,
                revision: 1,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
            },
        );
        let footprint = Some(crate::node_pairs::Footprint {
            length_m: 1.2,
            width_m: 0.8,
            field_side_margin_m: 0.2,
            field_front_margin_m: 0.3,
        });
        let driving = RobotInput {
            reported_task: Some(wait),
            reported_executing: Some(wait),
            route_next: Some(2),
            released_until: Some(3),
            footprint,
            drive: DriveNow {
                speed: 1.0,
                decel: Some(0.5),
                ..DriveNow::default()
            },
            ..handed_over(input(robot, 6.0, 0.0, false), ROUTE_WINDOW_CONTRACT, &[])
        };
        let standing = RobotInput {
            footprint,
            ..input(other, 20.0, 0.0, true)
        };
        let inputs = [driving, standing];

        core.begin_tick(&inputs);
        let link = |from: &str, to: &str| (from.to_owned(), to.to_owned());
        let place = |l, from_m, to_m| Place {
            link: l,
            from_m,
            to_m,
        };
        let here = &core.robot_places[&robot];
        assert!(here.outline.is_some(), "its outline is in the table");
        assert_eq!(here.body, [place(link("N1", "N2"), 2.0, 2.0)]);
        assert_eq!(
            here.let_on,
            [
                place(link("N1", "N2"), 2.0, 4.0),
                place(link("N2", "N3"), 0.0, 4.0)
            ],
            "to the end of its release"
        );
        // 1 m/s, slowing at 0.5 m/s² a release's latency late.
        #[allow(clippy::cast_precision_loss, reason = "a few hundred ms")]
        let reach = 1.0 / (2.0 * 0.5) + RELEASE_LATENCY_MS as f64 / 1_000.0;
        assert_eq!(here.shadow.len(), 1, "{:?}", here.shadow);
        assert!((here.shadow[0].to_m - (2.0 + reach)).abs() < 1e-9);
        let there = &core.robot_places[&other];
        assert!(there.body.is_empty(), "at a node: {there:?}");
        assert!(there.let_on.is_empty() && there.shadow.is_empty());
    }

    /// Two links crossing half way along with no node there, `A0 → A1` east
    /// and `B0 → B1` north, each one's nodes 10 m from the other link, with
    /// carriers on them that drive by releases: `a` at `A0` to drive to `A1`,
    /// let on no further yet, and `b` at `b_y` along the second, on its way to
    /// `B1` and let on to it, or with `b_idle`, standing there with no route.
    pub(super) fn crossing(b_y: f64, b_idle: bool) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
        crossing_with(b_y, b_idle, Vec::new(), Vec::new())
    }

    /// [`crossing`] on a network with `more_nodes` and `more_links` besides.
    fn crossing_with(
        b_y: f64,
        b_idle: bool,
        more_nodes: Vec<RouteNode>,
        more_links: Vec<RouteLink>,
    ) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
        use crate::drive_shadow::DriveNow;
        let mut nodes = vec![
            node("A0", 0.0, 0.0),
            node("A1", 20.0, 0.0),
            node("B0", 10.0, -10.0),
            node("B1", 10.0, 10.0),
        ];
        nodes[1].service_point = true;
        nodes[3].service_point = true;
        nodes.extend(more_nodes);
        let mut links = vec![link("A", "A0", "A1"), link("B", "B0", "B1")];
        links.extend(more_links);
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let footprint = Some(crate::node_pairs::Footprint {
            length_m: 1.2,
            width_m: 0.8,
            field_side_margin_m: 0.2,
            field_front_margin_m: 0.3,
        });
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mut inputs = Vec::new();
        for (robot, route, until, (x, y)) in [
            (a, ["A0", "A1"], 0, (0.0, 0.0)),
            (b, ["B0", "B1"], 1, (10.0, b_y)),
        ] {
            if robot == b && b_idle {
                inputs.push(RobotInput {
                    footprint,
                    ..input(b, x, y, true)
                });
                continue;
            }
            let task = Uuid::new_v4();
            core.wait_moves.insert(
                robot,
                ParkMove {
                    task,
                    node: route[1].to_owned(),
                    accepted: true,
                    keeps_off_ends: false,
                },
            );
            core.take_route(robot, task, route.map(str::to_owned).to_vec(), (x, y));
            core.releases.insert(
                robot,
                RouteRelease {
                    task,
                    attempt: 0,
                    until,
                    revision: 1,
                    floor: 0,
                    doors: Vec::new(),
                    short_since: None,
                },
            );
            inputs.push(RobotInput {
                reported_task: Some(task),
                reported_executing: Some(task),
                route_next: Some(1),
                released_until: Some(until),
                footprint,
                drive: DriveNow {
                    speed: if robot == b { 1.0 } else { 0.0 },
                    ..DriveNow::default()
                },
                ..handed_over(input(robot, x, y, false), ROUTE_WINDOW_CONTRACT, &[])
            });
        }
        (core, [a, b], inputs)
    }

    pub(super) fn release_grew(d: &TickDecision, robot: Uuid) -> bool {
        d.interrupts
            .iter()
            .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::Release { .. }))
    }

    /// Of two robots that ask in one tick for links that cross, the one
    /// asking later is not let on across what the first was just let on.
    #[test]
    fn of_two_asking_at_once_across_each_other_one_is_let_on() {
        let (mut core, [a, b], inputs) = crossing(-6.0, false);
        core.releases.get_mut(&b).unwrap().until = 0;
        let mut inputs = inputs;
        inputs[1].released_until = Some(0);
        inputs[1].position = (10.0, -10.0);
        let d = core.begin_tick(&inputs);
        assert_eq!(
            [release_grew(&d, a), release_grew(&d, b)]
                .iter()
                .filter(|g| **g)
                .count(),
            1,
            "{:?}",
            d.interrupts
        );
        let held = if release_grew(&d, a) { b } else { a };
        assert!(matches!(core.node_waits[&held].kind, WaitKind::Shadow(_)));
    }

    /// A robot standing with no route on a link across the way a robot asks
    /// for holds it short of it, and stands in its way: the way round keeps
    /// off the node past that link. One held short of a node another stands
    /// at waits for the node, as before.
    #[test]
    fn a_robot_standing_on_a_link_across_the_way_stands_in_it() {
        let (mut core, [a, b], inputs) = crossing(1.0, true);
        core.begin_tick(&inputs);
        let wait = &core.node_waits[&a];
        assert!(matches!(wait.kind, WaitKind::Shadow(_)), "{wait:?}");
        assert_eq!(wait.holders, [b]);
        let off = core.standing_in_the_way(a, &inputs).expect("in the way");
        assert!(off.contains("A1"), "{off:?}");

        let (mut core, [a, _], mut inputs) = crossing(-6.0, false);
        let at_a1 = Uuid::new_v4();
        inputs.push(RobotInput {
            footprint: inputs[0].footprint,
            ..input(at_a1, 20.0, 0.0, true)
        });
        core.begin_tick(&inputs);
        assert_eq!(core.node_waits[&a].kind, WaitKind::Node, "the node first");
    }

    /// The crossing with `a` standing, with no route, on its link at the
    /// crossing, across the way `b` drives at `b_y` on to `B1`.
    pub(super) fn standing_across(b_y: f64) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
        let (mut core, [a, b], mut inputs) = crossing(b_y, false);
        core.clear_route(a);
        core.wait_moves.remove(&a);
        inputs[0] = RobotInput {
            footprint: inputs[0].footprint,
            ..input(a, 10.0, 0.0, true)
        };
        (core, [a, b], inputs)
    }

    /// A robot paused for a body on its way is resumed once its route ends, as
    /// one paused for a zone is.
    #[test]
    fn a_robot_paused_for_a_body_is_resumed_once_its_route_ends() {
        let (mut core, [_, b], mut inputs) = standing_across(-1.5);
        core.begin_tick(&inputs);
        assert!(core.shadow_paused.contains_key(&b));
        // The move ends with its route; a move still under way with no route
        // has its route taken back.
        core.wait_moves.remove(&b);
        core.clear_route(b);
        assert!(!core.shadow_paused.contains_key(&b));
        inputs[1].paused = true;
        let d = core.begin_tick(&inputs);
        assert!(sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    }

    /// A robot paused for a body on its way and holding still is not resumed
    /// by the resend of holds that disagree with reports, however long the
    /// body stands: the shadow holds it, not a zone.
    #[test]
    fn a_robot_paused_for_a_body_is_not_resumed_while_the_body_stands() {
        let (mut core, [a, b], mut inputs) = standing_across(-1.5);
        assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
        core.finish_tick();
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        for _ in 0..3 {
            let d = core.begin_tick(&inputs);
            core.finish_tick();
            assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
            assert_eq!(core.shadow_paused[&b], [a]);
            core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
        }
    }

    /// The Resume that lets a robot go once the body is off its way is sent
    /// again if it did not land, and traffic letting go a robot it held too
    /// does not resume it while the body stands.
    #[test]
    fn a_robot_let_go_by_its_shadow_is_resumed_again_and_not_by_traffic_while_the_body_stands() {
        let (mut core, [_, b], mut inputs) = standing_across(-1.5);
        core.begin_tick(&inputs);
        core.finish_tick();
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        core.begin_tick(&inputs);
        core.finish_tick();
        inputs[0].position = (18.0, 0.0);
        assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Resume));
        core.interrupt_undelivered(b, &Interrupt::Resume);
        core.finish_tick();
        let mut again = 0;
        for _ in 0..3 {
            core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
            let d = core.begin_tick(&inputs);
            core.finish_tick();
            again += usize::from(sent_to(&d, b, &Interrupt::Resume));
        }
        assert!(again >= 1, "resumed again: {again}");

        let (mut core, [a, b], mut inputs) = standing_across(-1.5);
        core.begin_tick(&inputs);
        core.finish_tick();
        core.paused.insert(b);
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        let d = core.begin_tick(&inputs);
        assert!(!core.paused.contains(&b), "traffic let it go");
        assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
        assert_eq!(core.shadow_paused[&b], [a]);
    }

    /// A robot that comes to stand at a node beside a way already let on to
    /// another robot, after it was let on, pauses that robot as a body on the
    /// way off every node would: node holds keep robots off such a way only
    /// before it is let on.
    #[test]
    fn a_body_at_a_node_on_a_way_already_let_on_pauses_the_robot_let_on() {
        let (mut core, [a, b], inputs) = crossing_with(
            -1.5,
            false,
            vec![node("C", 10.0, 0.0), node("C1", 14.0, 4.0)],
            vec![link("C-out", "C", "C1")],
        );
        core.clear_route(a);
        core.wait_moves.remove(&a);
        let mut inputs = inputs;
        inputs[0] = RobotInput {
            footprint: inputs[0].footprint,
            ..input(a, 10.0, 0.0, true)
        };
        let d = core.begin_tick(&inputs);
        assert!(sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
        assert_eq!(core.shadow_paused[&b], [a]);

        // Off the way's nodes and far from it, the robot at a node pauses no one.
        let (mut core, [a, b], mut inputs) = crossing_with(
            -1.5,
            false,
            vec![node("C", 30.0, 0.0), node("C1", 34.0, 4.0)],
            vec![link("C-out", "C", "C1")],
        );
        core.clear_route(a);
        core.wait_moves.remove(&a);
        inputs[0] = RobotInput {
            footprint: inputs[0].footprint,
            ..input(a, 30.0, 0.0, true)
        };
        let d = core.begin_tick(&inputs);
        assert!(!sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
    }

    /// A body that goes silent where it stands, on a link or at a node, still
    /// stands there for the drive shadow: losing word of it is no word that it
    /// moved off the way. The robot paused for it stays paused until a fresh
    /// report puts the body off the way.
    #[test]
    fn a_body_that_goes_silent_does_not_let_a_shadow_paused_robot_go() {
        let silence = |inputs: &mut Vec<RobotInput>| {
            inputs[1].paused = true;
            inputs[1].drive.speed = 0.0;
            inputs[0].silent = true;
            inputs[0].available = false;
        };

        let (mut core, [a, b], mut inputs) = standing_across(-1.5);
        assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
        core.finish_tick();
        silence(&mut inputs);
        let held = core.begin_tick(&inputs);
        assert!(!sent_to(&held, b, &Interrupt::Resume), "{held:?}");
        assert_eq!(core.shadow_paused[&b], [a]);
        core.finish_tick();
        inputs[0].silent = false;
        inputs[0].available = true;
        inputs[0].position = (18.0, 0.0);
        let clear = core.begin_tick(&inputs);
        assert!(sent_to(&clear, b, &Interrupt::Resume), "{clear:?}");

        let (mut core, [a, b], mut inputs) = crossing_with(
            -1.5,
            false,
            vec![node("C", 10.0, 0.0), node("C1", 14.0, 4.0)],
            vec![link("C-out", "C", "C1")],
        );
        core.clear_route(a);
        core.wait_moves.remove(&a);
        inputs[0] = RobotInput {
            footprint: inputs[0].footprint,
            ..input(a, 10.0, 0.0, true)
        };
        assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
        core.finish_tick();
        silence(&mut inputs);
        let held = core.begin_tick(&inputs);
        assert!(
            !sent_to(&held, b, &Interrupt::Resume),
            "at a node: {held:?}"
        );
        assert_eq!(core.shadow_paused[&b], [a]);
    }

    /// A robot the drive shadow paused that goes silent itself is neither
    /// resumed nor judged again while it is not heard: its pause stands as it
    /// was. Heard again with the body still on its way, it stays paused.
    #[test]
    fn a_shadow_paused_robot_that_goes_silent_is_not_resumed() {
        let (mut core, [a, b], mut inputs) = standing_across(-1.5);
        assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
        core.finish_tick();
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        inputs[1].silent = true;
        inputs[1].available = false;
        let d = core.begin_tick(&inputs);
        core.finish_tick();
        assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
        assert_eq!(core.shadow_paused[&b], [a]);

        inputs[1].silent = false;
        inputs[1].available = true;
        let d = core.begin_tick(&inputs);
        assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
        assert_eq!(core.shadow_paused[&b], [a]);
    }

    /// A robot that halts as it comes within a node's arrival radius stands
    /// short of the node, on the link it came by. Read there by the drive
    /// shadow, its body pauses a robot whose way passes close by that spot,
    /// though at the node's centre, where node holds read it, it would not.
    #[test]
    fn a_robot_standing_short_of_a_node_has_its_body_where_it_stands() {
        let scene = |a_x: f64| {
            let (mut core, [a, b], mut inputs) = crossing_with(
                -1.5,
                false,
                vec![
                    node("W", 9.0, 0.0),
                    node("C", 11.3, 0.0),
                    node("E", 14.0, 0.0),
                ],
                vec![link("W-C", "W", "C"), link("C-E", "C", "E")],
            );
            core.clear_route(a);
            core.wait_moves.remove(&a);
            inputs[0] = RobotInput {
                footprint: inputs[0].footprint,
                ..input(a, a_x, 0.0, true)
            };
            (core, [a, b], inputs)
        };

        let (mut core, [a, b], inputs) = scene(11.3);
        let d = core.begin_tick(&inputs);
        assert!(core.robot_places[&a].body.is_empty(), "at the centre");
        assert!(!sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);

        let (mut core, [a, b], inputs) = scene(11.06);
        let d = core.begin_tick(&inputs);
        let body = &core.robot_places[&a].body;
        assert_eq!(body.len(), 1, "{body:?}");
        assert_eq!(body[0].link, ("W".to_owned(), "C".to_owned()));
        assert!((body[0].from_m - 2.06).abs() < 1e-9, "{body:?}");
        assert!(sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
        assert_eq!(core.shadow_paused[&b], [a]);
    }

    /// Two robots let on whose shadows each reach the other's body are both
    /// paused, and a warning stands on each naming the other by serial number;
    /// once one is no longer paused for the other, both warnings clear.
    #[test]
    fn two_robots_paused_for_each_other_stand_under_a_warning() {
        let (mut core, [a, b], mut inputs) = crossing(-1.0, false);
        core.releases.get_mut(&a).unwrap().until = 1;
        inputs[0].released_until = Some(1);
        inputs[0].position = (9.0, 0.0);
        inputs[0].drive.speed = 1.0;
        inputs[0].serial_number = Some("R-A".to_owned());
        inputs[1].serial_number = Some("R-B".to_owned());
        let d = core.begin_tick(&inputs);
        assert!(
            sent_to(&d, a, &Interrupt::Pause) && sent_to(&d, b, &Interrupt::Pause),
            "{:?}",
            d.interrupts
        );
        let warning = |core: &FleetCore, robot: Uuid| {
            core.active_alarms()
                .find(|x| x.code.as_str() == SHADOW_HEAD_ON_CODE && x.source == robot.to_string())
                .map(|x| (x.grade, x.params.get("holders").cloned()))
        };
        assert_eq!(
            warning(&core, a),
            Some((AlarmGrade::Warning, Some("R-B".to_owned())))
        );
        assert_eq!(
            warning(&core, b),
            Some((AlarmGrade::Warning, Some("R-A".to_owned())))
        );

        core.clear_route(b);
        core.begin_tick(&inputs);
        assert_eq!(warning(&core, a), None);
        assert_eq!(warning(&core, b), None);
    }

    /// Where a robot stands is read once as the tick begins, and read again
    /// for one that has moved since: a robot read on one link and now on
    /// another holds the ends of the one it is on.
    #[test]
    fn a_robot_that_moved_since_the_tick_began_holds_where_it_is() {
        let (mut core, [a, _], mut inputs) = standing_across(-6.0);
        inputs[0].position = (5.0, 0.0);
        core.read_spots(&inputs);
        let holds = core.node_holds(&inputs, &HashMap::new());
        let holds_node =
            |holds: &NodeHolds, n: &str| holds.nodes.get(n).is_some_and(|h| h.contains(&a));
        assert!(holds_node(&holds, "A0") && holds_node(&holds, "A1"));

        inputs[0].position = (10.2, -5.0);
        let holds = core.node_holds(&inputs, &HashMap::new());
        assert!(holds_node(&holds, "B0") && holds_node(&holds, "B1"));
        assert!(!holds_node(&holds, "A0") && !holds_node(&holds, "A1"));
    }

    /// A robot on a task along a line of seven nodes 4 m apart, let drive to
    /// `N4`, and the input it reports from there.
    fn unheard_way_scene() -> (FleetCore, Uuid, RobotInput) {
        let nodes: Vec<RouteNode> = (0..7)
            .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
            .collect();
        let links: Vec<RouteLink> = (0..6)
            .flat_map(|i| two_way(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
            .collect();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        let route: Vec<String> = (0..7).map(|i| format!("N{i}")).collect();
        core.take_route(robot, task, route, (2.0, 0.0));
        core.releases.insert(
            robot,
            RouteRelease {
                task,
                attempt: 0,
                until: 4,
                revision: 1,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
            },
        );
        let at = RobotInput {
            reported_task: Some(task),
            reported_executing: Some(task),
            route_next: Some(1),
            released_until: Some(4),
            ..handed_over(input(robot, 2.0, 0.0, false), ROUTE_WINDOW_CONTRACT, &[])
        };
        (core, robot, at)
    }

    /// Whether the robot of `at` holds `N4`.
    fn holds_n4(core: &mut FleetCore, at: &RobotInput) -> bool {
        let inputs = std::slice::from_ref(at);
        core.read_spots(inputs);
        let (_, holds) = core.progress_and_holds(inputs);
        holds
            .nodes
            .get("N4")
            .is_some_and(|h| h.contains(&at.robot_id))
    }

    /// A robot not heard from whose task ends keeps holding the way it was let
    /// drive: the end may not have reached it, and it drives on. Heard again, it
    /// keeps the way while it still runs the task and lets it go once it says
    /// it no longer does. A robot heard throughout lets the way go with the
    /// task.
    #[test]
    fn a_robot_not_heard_from_keeps_the_way_it_was_let_drive_when_its_task_ends() {
        let (mut core, robot, mut at) = unheard_way_scene();
        at.silent = true;
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(holds_n4(&mut core, &at), "let drive to N4");
        core.clear_route(robot);
        assert!(
            holds_n4(&mut core, &at),
            "not heard: the end may not reach it"
        );
        at.silent = false;
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(holds_n4(&mut core, &at), "heard, still on the task");
        at.reported_task = None;
        at.reported_executing = None;
        at.route_next = None;
        at.released_until = None;
        at.position = (8.0, 0.0);
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(!holds_n4(&mut core, &at), "heard, off the task");

        let (mut core, robot, at) = unheard_way_scene();
        core.keep_unheard_ways(std::slice::from_ref(&at));
        core.clear_route(robot);
        assert!(!holds_n4(&mut core, &at), "heard throughout");
    }

    /// Across a restart the way is kept while the robot has not been heard
    /// again, registered or not, held once it is heard still on the task, and
    /// let go once the claim window after the hand-over passes without it.
    #[test]
    fn a_way_kept_across_a_restart_waits_for_its_robot_to_be_heard() {
        let (mut before, robot, mut at) = unheard_way_scene();
        at.silent = true;
        before.keep_unheard_ways(std::slice::from_ref(&at));
        before.clear_route(robot);
        let restarted = || {
            let (mut core, _, _) = unheard_way_scene();
            core.clear_route(robot);
            core.releases.clear();
            core.set_claim_window_ms(1_000);
            core.restore(through_the_ledger(&before, &[]));
            core
        };
        let mut core = restarted();
        core.keep_unheard_ways(&[]);
        at.silent = false;
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(
            holds_n4(&mut core, &at),
            "restarted: heard, still on the task"
        );

        let mut core = restarted();
        core.clock.advance(1_000).unwrap();
        core.keep_unheard_ways(&[]);
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(!holds_n4(&mut core, &at), "restarted: not heard in time");

        let mut core = restarted();
        let registered = RobotInput {
            heard: false,
            reported_executing: None,
            ..at.clone()
        };
        core.keep_unheard_ways(std::slice::from_ref(&registered));
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(
            holds_n4(&mut core, &at),
            "restarted: registered, not yet heard, then heard on the task"
        );
    }

    /// A robot that drives by releases, called back for work on its way to a
    /// wait node, is not stopped where it is: its release grows no further, and
    /// its move is cancelled once it stands at the node its release ends at.
    /// See ADR-106 D3.
    #[test]
    fn a_robot_called_back_stops_at_the_end_of_its_release() {
        let mut nodes: Vec<RouteNode> = (0..7)
            .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
            .collect();
        nodes[0].service_point = true;
        let links: Vec<RouteLink> = (0..6)
            .flat_map(|i| two_way(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
            .collect();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let robot = Uuid::new_v4();
        let wait = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task: wait,
                node: "N0".to_owned(),
                accepted: true,
                keeps_off_ends: false,
            },
        );
        let route: Vec<String> = (0..7).rev().map(|i| format!("N{i}")).collect();
        core.take_route(robot, wait, route.clone(), (22.0, 0.0));
        core.releases.insert(
            robot,
            RouteRelease {
                task: wait,
                attempt: 0,
                until: 1,
                revision: 1,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
            },
        );
        // Driving `wait` towards route node `next`, holding up to `held`.
        let at = |x: f64, next: usize, held: usize| RobotInput {
            reported_task: Some(wait),
            reported_executing: Some(wait),
            route_next: Some(next),
            released_until: Some(held),
            ..handed_over(input(robot, x, 0.0, false), ROUTE_WINDOW_CONTRACT, &[])
        };
        let (mission, _) = nav_mission_to("N6");
        core.submit_mission(mission).unwrap();
        let cancelled =
            |d: &TickDecision| sent_to(d, robot, &Interrupt::CancelTask { task_id: wait });
        let d = core.begin_tick(&[at(22.0, 1, 1)]);
        assert!(!cancelled(&d), "not on the link: {:?}", d.interrupts);
        assert!(core.calling_back.contains_key(&robot));
        let until = core.releases[&robot].until;
        let d = core.begin_tick(&[at(19.0, 2, until)]);
        assert!(!cancelled(&d), "not on the link: {:?}", d.interrupts);
        assert!(
            !d.interrupts
                .iter()
                .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::Release { .. })),
            "its release grows no further: {:?}",
            d.interrupts
        );
        assert_eq!(core.releases[&robot].until, until);
        let end = 4.0 * (6.0 - f64::from(u32::try_from(until).unwrap()));
        let d = core.begin_tick(&[at(end, until + 1, until)]);
        assert!(
            cancelled(&d),
            "at the node its release ends at: {:?}",
            d.interrupts
        );
    }

    /// A robot stopped on the edge of a node's arrival radius, a hair outside
    /// it and turned across the link it came along for its next one, sets off
    /// from that node, as one standing at it: read as on the link, it would face
    /// across it and could set off for none. Halfway along the link, turned the
    /// same, it still can set off for none.
    #[test]
    fn a_robot_turned_on_the_edge_of_a_node_sets_off_from_it() {
        let core = wait_core();
        let world = core.world.as_ref().expect("a world");
        let mut robot = charge_input(Uuid::new_v4(), 10.0 - 0.21, 0.0, false, 0.95, vec![]);
        robot.theta = std::f64::consts::FRAC_PI_2;
        assert_eq!(world.starts(&robot), vec![("M".to_owned(), 0.0)]);
        robot.position = (15.0, 0.0);
        assert!(world.starts(&robot).is_empty());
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

    /// A line A(0)—M(10)—B(20)—C(35) with no charger: `A` and `C` service
    /// points, `M` inside the wait zone `ZM`, `B` where work ends. `A` waits
    /// only `lift` robots; `M` and `C` any model.
    pub(super) fn work_wait_core() -> FleetCore {
        let mut nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
            node("C", 35.0, 0.0),
        ];
        for n in &mut nodes {
            n.service_point = n.id == "A" || n.id == "C";
            if n.id == "A" {
                n.wait_models = vec!["lift".into()];
            }
        }
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[
                two_way("AM", "A", "M"),
                two_way("MB", "M", "B"),
                two_way("BC", "B", "C"),
            ]
            .concat(),
        );
        let mut wait = square_zone("ZM", 5.0, 15.0);
        wait.tags = vec![probe_world::ZoneTaxonomy::Wait];
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![wait])
    }

    /// A wait move sent again after it was not taken keeps off the route ends
    /// other robots came to hold since it was chosen, not only the ones it was
    /// chosen keeping off. See ADR-103 D5.
    #[test]
    fn a_wait_move_sent_again_keeps_off_a_route_end_that_came_since() {
        let nodes = vec![
            node("S", 0.0, 0.0),
            node("E", 10.0, 0.0),
            node("W", 20.0, 0.0),
            node("X", 10.0, 10.0),
            node("Y", 0.0, -10.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[
                two_way("SE", "S", "E"),
                two_way("EW", "E", "W"),
                two_way("SX", "S", "X"),
                two_way("XW", "X", "W"),
                two_way("YE", "Y", "E"),
            ]
            .concat(),
        );
        let mut wait = square_zone("ZW", 15.0, 25.0);
        wait.tags = vec![probe_world::ZoneTaxonomy::Wait];
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![wait]);
        let (done, going) = (Uuid::new_v4(), Uuid::new_v4());
        let route_of = |d: &TickDecision| {
            d.dispatches
                .iter()
                .find(|d| d.robot_id == done)
                .map(|d| (d.task_uuid, d.spec.parameters["route"].clone()))
        };

        let inputs = [input(done, 0.0, 0.0, true), input(going, 0.0, -10.0, false)];
        let d = core.begin_tick(&inputs);
        let (first, route) = route_of(&d).expect("sent to wait");
        assert_eq!(route, serde_json::json!(["S", "E", "W"]), "the short way");
        core.dispatch_not_taken(first, done);
        core.finish_tick();

        core.routes.insert(going, vec!["Y".into(), "E".into()]);
        let d = core.begin_tick(&inputs);
        let (again, route) = route_of(&d).expect("sent again");
        assert_eq!(again, first, "the same move");
        assert_eq!(
            route,
            serde_json::json!(["S", "X", "W"]),
            "not through E, where a route ends now"
        );
    }

    /// A wait node's own model list comes before the list of the wait zone it
    /// stands in. See ADR-104.
    #[test]
    fn a_wait_nodes_own_list_comes_before_its_zones() {
        let mut core = work_wait_core();
        let world = core.world.as_mut().unwrap();
        for zone in &mut world.zones {
            zone.wait_models = vec!["other".into()];
        }
        let m = world.graph.nodes().find(|n| n.id == "M").unwrap().clone();
        assert_eq!(world.wait_tier(&m, Some("other")), Some(WaitTier::Own));
        assert_eq!(world.wait_tier(&m, Some("lift")), None);
        let mut listed = m.clone();
        listed.wait_models = vec!["lift".into()];
        assert_eq!(world.wait_tier(&listed, Some("lift")), Some(WaitTier::Own));
        assert_eq!(world.wait_tier(&listed, Some("other")), None);
        assert_eq!(world.wait_tier(&listed, None), None);
    }

    /// A site that keeps robots where their work ended sends none to wait, and
    /// a robot carrying a payload is not sent: the payload hold decides where
    /// it goes. See ADR-104.
    #[test]
    fn a_robot_done_with_its_work_stays_on_a_staying_site_or_with_a_payload() {
        let robot = Uuid::new_v4();
        let mut core = work_wait_core();
        core.set_site_policy(SitePolicy {
            work_done: WorkDone::Stay,
            ..SitePolicy::default()
        });
        let d = core.begin_tick(&[input(robot, 20.0, 0.0, true)]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);

        let mut core = work_wait_core();
        let laden = RobotInput {
            reported_load: Some(true),
            ..input(robot, 20.0, 0.0, true)
        };
        let d = core.begin_tick(&[laden]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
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

    /// Robots 2.1 m long with a 0.3 m field margin, whose stands interfere 2 m
    /// apart in line.
    pub(super) fn carrier(input: RobotInput) -> RobotInput {
        RobotInput {
            footprint: Some(crate::node_pairs::Footprint {
                length_m: 2.1,
                width_m: 1.3,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.3,
            }),
            ..input
        }
    }

    /// A charger whose stand interferes with one another robot stands on is
    /// passed over like that one. See ADR-105.
    #[test]
    fn a_charger_beside_one_another_robot_stands_on_is_passed_over() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("B", 20.0, 0.0),
                node("B2", 22.0, 0.0),
            ],
            &[two_way("AB", "A", "B"), two_way("BB2", "B", "B2")].concat(),
        );
        let mut core = core_on_line(&graph, Vec::new())
            .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
            .with_charger(Box::new(StubCharger::new("dock2", (22.0, 0.0), 7_000.0)));
        let (low, standing) = (Uuid::new_v4(), Uuid::new_v4());
        let pick = |core: &mut FleetCore, sized: fn(RobotInput) -> RobotInput| {
            let inputs = [
                sized(charge_input(low, 0.0, 0.0, true, 0.1, vec![])),
                sized(charge_input(standing, 20.0, 0.0, true, 0.95, vec![])),
            ];
            core.refresh_node_pairs(&inputs);
            core.reserve_free_charger(&inputs[0], &inputs, &mut HashSet::new())
                .map(|(charger, _)| charger.as_str().to_owned())
        };
        assert_eq!(pick(&mut core, |i| i).as_deref(), Some("dock2"));
        let mut core = core_on_line(&graph, Vec::new())
            .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
            .with_charger(Box::new(StubCharger::new("dock2", (22.0, 0.0), 7_000.0)));
        assert_eq!(pick(&mut core, carrier), None, "dock2 stands beside dock");

        // Nobody stands on `dock` yet, but a robot is on its way to charge there.
        let mut core = core_on_line(&graph, Vec::new())
            .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
            .with_charger(Box::new(StubCharger::new("dock2", (22.0, 0.0), 7_000.0)))
            .with_energy_policy(0.3, 0.9);
        let going = carrier(charge_input(Uuid::new_v4(), 0.0, 0.0, true, 0.1, vec![]));
        core.begin_tick(std::slice::from_ref(&going));
        assert!(core.charge_assignments.contains_key(&going.robot_id));
        let next = carrier(charge_input(low, 0.0, 0.0, true, 0.1, vec![]));
        assert!(
            core.reserve_free_charger(&next, &[going, next.clone()], &mut HashSet::new())
                .is_none(),
            "dock2 stands beside the dock another robot is sent to"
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
        full.reported_executing = Some(charge.task_id);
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

    /// A robot whose safety policy stopped its charge before the fleet
    /// restarted waits out what was left of its wait, with its alarm standing
    /// again, and then goes to another free charger first: sent at once to the
    /// charger it stopped at, it would stop there again.
    #[test]
    fn a_stopped_charge_is_remembered_across_a_restart() {
        let two_chargers = || {
            charge_core().with_charger(Box::new(StubCharger::new("dock-2", (10.0, 0.0), 7_000.0)))
        };
        let mut before = two_chargers();
        let robot = Uuid::new_v4();
        let (first, charge) = charging_at_any(&mut before, robot);
        let stopped = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: charge,
            error: probe_fleet_interface::CHARGE_STOPPED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![stopped])]);
        let idle = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
        let waited_ms = 125_000;
        for _ in 0..waited_ms / DEFAULT_TICK_DT_MS {
            before.begin_tick(std::slice::from_ref(&idle));
        }

        let mut core = two_chargers();
        core.restore(through_the_ledger(&before, &[]));
        let step = restart_state::KEPT_WAIT_STEP_MS;
        let left = (CHARGE_RETRY_FIRST_MS - waited_ms).div_ceil(step) * step;
        for _ in 1..left / DEFAULT_TICK_DT_MS {
            let d = core.begin_tick(std::slice::from_ref(&idle));
            assert!(d.dispatches.is_empty(), "within what was left of the wait");
        }
        let alarm = standing(&core, CHARGE_STOPPED_CODE, robot).expect("raised again");
        assert_eq!(alarm.params["charger"], first);
        assert_eq!(alarm.params["wait_s"], "300");
        let (second, _) = charging_at_any(&mut core, robot);
        assert_ne!(second, first, "another free charger first");
    }

    /// A jump in a charging robot's `SoC` before the fleet restarted stands its
    /// alarm again after it: the reading is still not to be trusted until the
    /// robot charges to its target.
    #[test]
    fn a_soc_jump_is_remembered_across_a_restart() {
        let robot = Uuid::new_v4();
        let mut before = charging_core(robot);
        for soc in [0.40, 0.52, 0.53] {
            before.begin_tick(&[charge_input(robot, 20.0, 0.0, false, soc, vec![])]);
            before.finish_tick();
        }
        let jump_alarm = |core: &FleetCore| {
            core.active_alarms()
                .find(|a| a.code.as_str() == CHARGE_SOC_JUMP_CODE && a.source == robot.to_string())
                .map(|a| (a.params["from_pct"].clone(), a.params["to_pct"].clone()))
        };
        let jumped = jump_alarm(&before).expect("raised before");

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.53, vec![])]);
        core.finish_tick();
        assert_eq!(jump_alarm(&core), Some(jumped));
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
            params: std::collections::BTreeMap::new(),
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

    pub(super) fn transport_order() -> Order {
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

    /// A transport carried to its end, each leg ending by a task event or, as a
    /// robot on the state stream reports it, only in its list of completed
    /// tasks; the robot then lists them in three more frames, as it does in
    /// every report. Returns the fleet and the carrier.
    fn transport_carried_to_its_end(by_state: bool) -> (FleetCore, Uuid) {
        let mut core = core_with_world();
        core.submit_order(transport_order(), "MES-T").unwrap();
        let carrier = Uuid::new_v4();
        let mut leg = core
            .begin_tick(&[input(carrier, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        let mut ended = Vec::new();
        for at in [10.0, 20.0] {
            core.confirm_dispatch(leg, carrier);
            core.finish_tick();
            ended.push(leg);
            let mut report = input(carrier, at, 0.0, true);
            if by_state {
                report.reported_completed.clone_from(&ended);
            } else {
                report.task_events = vec![
                    RobotTaskEvent::TaskStarted {
                        robot_id: carrier,
                        task_id: leg,
                    },
                    RobotTaskEvent::TaskCompleted {
                        robot_id: carrier,
                        task_id: leg,
                    },
                ];
            }
            if let Some(next) = core.begin_tick(&[report]).dispatches.first() {
                leg = next.task_uuid;
            }
        }
        core.finish_tick();
        for _ in 0..3 {
            let mut again = input(carrier, 20.0, 0.0, true);
            if by_state {
                again.reported_completed.clone_from(&ended);
            }
            core.begin_tick(&[again]);
            core.finish_tick();
        }
        (core, carrier)
    }

    /// A robot that reports its work done only over the state stream ends a
    /// transport as one that sends task events does: the history hears the
    /// same events in the same order, the mission completes, the fleet forgets
    /// the payload it delivered and the route, and the completed list the robot
    /// repeats frame after frame ends nothing twice.
    #[test]
    fn a_transport_reported_done_by_state_ends_as_one_reported_by_events() {
        let (by_events, events_carrier) = transport_carried_to_its_end(false);
        let (by_state, state_carrier) = transport_carried_to_its_end(true);
        assert_eq!(event_names(&by_state), event_names(&by_events));
        for (core, carrier) in [(&by_events, events_carrier), (&by_state, state_carrier)] {
            assert_eq!(core.missions()[0].state(), MissionState::Completed);
            assert!(!core.laden.contains(&carrier), "the payload was delivered");
            assert_eq!(core.route_of(carrier), None);
            assert!(core.held().is_empty());
        }
        let completed = |core: &FleetCore| {
            event_names(core)
                .iter()
                .filter(|name| **name == "TaskCompleted")
                .count()
        };
        assert_eq!(completed(&by_state), 2, "each leg once");
    }

    /// A task the robot reports done over its state stream settles the course
    /// change its cancel made, as a `TaskCompleted` event does: a cancel of it
    /// that goes undelivered after does not undo the change.
    #[test]
    fn a_task_reported_done_by_state_settles_its_course_change() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        core.note_course_change(&input(carrier, 20.0, 0.0, true), Some(delivery));
        assert!(core.changed_at.contains_key(&carrier));

        core.reconcile_mission_progress(carrier, None, None, &[delivery]);
        core.interrupt_undelivered(carrier, &Interrupt::CancelTask { task_id: delivery });
        assert!(
            core.changed_at.contains_key(&carrier),
            "the change stood once the task ended"
        );
    }

    /// A stop that waits on work under way stands as a caution once it has
    /// waited long, counting what it waits on, and clears once that ends.
    #[test]
    fn a_stop_waiting_long_on_work_under_way_stands_until_it_drains() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        core.begin_stop(false);
        let standing = |core: &FleetCore| {
            core.active_alarms()
                .find(|a| a.code.as_str() == STOP_WAITING_CODE)
                .cloned()
        };
        core.judge_long_waits();
        assert!(standing(&core).is_none(), "not long yet");

        core.clock.advance(LONG_WAIT_AFTER_MS).unwrap();
        core.judge_long_waits();
        let alarm = standing(&core).expect("waited long");
        assert_eq!(alarm.grade, AlarmGrade::Caution);
        assert_eq!(alarm.params.get("missions"), Some(&"1".to_owned()));

        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: carrier,
                task_id: delivery,
            }],
        );
        core.judge_long_waits();
        assert!(standing(&core).is_none(), "drained");
    }

    /// A stop that waits on a held mission alone, on a site that has it wait for
    /// held missions, stands with that mission counted and says a person ends
    /// it: three zero counts and "it goes on once they end" would say nothing
    /// holds the stop. It clears once the mission is settled.
    #[test]
    fn a_stop_waiting_long_on_a_held_mission_counts_it() {
        let (mut core, _host, _carrier, mission) = held_transport();
        core.set_site_policy(SitePolicy {
            on_stop: HeldOnStop::Wait,
            ..SitePolicy::default()
        });
        core.begin_stop(false);
        core.judge_long_waits();
        core.clock.advance(LONG_WAIT_AFTER_MS).unwrap();
        core.judge_long_waits();
        let alarm = core
            .active_alarms()
            .find(|a| a.code.as_str() == STOP_WAITING_CODE)
            .cloned()
            .expect("waited long");
        assert_eq!(alarm.params.get("held"), Some(&"1".to_owned()));
        assert!(
            alarm.message.contains("a person settles"),
            "{}",
            alarm.message
        );
        core.settle_held(mission, &Settlement::Unknown).unwrap();
        core.judge_long_waits();
        assert!(
            core.active_alarms()
                .all(|a| a.code.as_str() != STOP_WAITING_CODE),
            "settled"
        );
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
        assert_eq!(
            core.redirect_held(mission, "A", Some("user-7")),
            Ok(carrier)
        );
        assert!(core.held().is_empty(), "under way again");
        let shown = core.redirect_of(carrier).expect("the robot carries it out");
        assert_eq!(
            (shown.place.as_str(), shown.by.as_deref()),
            ("A", Some("user-7"))
        );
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
        assert!(
            core.redirect_of(carrier).is_none(),
            "nothing to show once there"
        );
        assert!(takes_new_work(&mut core, carrier), "the robot is free");
    }

    /// Sent on to the order's own destination, the order completes there.
    #[test]
    fn a_held_mission_sent_to_its_own_destination_completes_the_order() {
        let (mut core, host, carrier, mission) = held_transport();
        assert_eq!(core.redirect_held(mission, "B", None), Ok(carrier));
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

        assert_eq!(core.redirect_held(mission, "M", None), Ok(carrier));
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
            core.redirect_held(mission, "A", None),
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
            core.redirect_held(mission, "NOWHERE", None),
            Err(HoldError::UnknownPlace)
        );
        assert_eq!(core.held().len(), 1, "still held");
        assert_eq!(
            core.redirect_held(Uuid::new_v4(), "A", None),
            Err(HoldError::NotHeld)
        );
    }

    /// Sent on and stopped again, it is held again for what it was held for,
    /// and a restart in between keeps where it was going.
    #[test]
    fn a_redirect_survives_a_restart_and_a_second_stop() {
        let (mut core1, _host, carrier, mission) = held_transport();
        core1.redirect_held(mission, "A", None).unwrap();
        let mut core2 = core_with_world();
        core2.restore(through_the_ledger(&core1, &[]));
        assert_eq!(core2.redirects, core1.redirects);

        let (mut core, _host, carrier2, mission) = held_transport();
        let _ = carrier;
        core.redirect_held(mission, "A", None).unwrap();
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

    /// A robot past the pickup of an order carries its payload, as the fleet
    /// judges it, though the memory of payloads left between orders says
    /// nothing of it: the console reads the judgement, not the memory. With no
    /// pick step people load it at the pickup, so it may be either side until
    /// the next leg drives off.
    #[test]
    fn a_robot_past_its_pickup_is_judged_to_carry_the_payload() {
        let mut core = charge_core();
        core.submit_order(transport_order(), "MES-C").unwrap();
        let (carrier, idle) = (Uuid::new_v4(), Uuid::new_v4());
        let d1 = core.begin_tick(&[charge_input(carrier, 0.0, 0.0, true, 0.9, vec![])]);
        let pickup = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, carrier);
        core.finish_tick();
        assert_ne!(
            core.payload_judgements().get(&carrier).copied(),
            Some(PayloadJudgement::Present),
            "on its way to the pickup"
        );
        core.begin_tick(&[charge_input(
            carrier,
            10.0,
            0.0,
            false,
            0.9,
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
        assert_eq!(
            core.payload_judgements().get(&carrier),
            Some(&PayloadJudgement::Unknown),
            "standing at the pickup"
        );
        let d2 = core.begin_tick(&[charge_input(carrier, 10.0, 0.0, true, 0.9, vec![])]);
        let drop_leg = d2
            .dispatches
            .iter()
            .find(|d| d.robot_id == carrier)
            .expect("the next leg")
            .task_uuid;
        core.confirm_dispatch(drop_leg, carrier);
        core.finish_tick();
        core.begin_tick(&[charge_input(
            carrier,
            10.0,
            0.0,
            false,
            0.9,
            vec![RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: drop_leg,
            }],
        )]);
        core.finish_tick();
        let judged = core.payload_judgements();
        assert_eq!(judged.get(&carrier), Some(&PayloadJudgement::Present));
        assert!(!core.remembers_payload(carrier));
        assert_eq!(judged.get(&idle), None);
        assert!(core.carrying_robots().contains(&carrier));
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
    pub(super) fn refusal(
        host: &crate::host_queue::QueuedHost,
        external_id: &str,
    ) -> HostRejectionReason {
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

    pub(super) fn order_state(core: &FleetCore, external_id: &str) -> OrderState {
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
    pub(super) fn pinned(id: &str) -> PinnedProtocol {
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
            pause_limit_s: Some(90),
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
        assert_eq!(
            step.protocol.as_ref().and_then(|p| p.body.pause_limit_s),
            Some(90),
            "the port's own pause limit, written into the body it runs"
        );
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

    /// A drive every route of which runs through an idle robot with no wait
    /// node to go to is held where its robot is, not sent up to it: it waits,
    /// raises an alarm naming that robot only past the drive-stall limit, and
    /// goes once the robot no longer stands so. See ADR-104.
    #[test]
    fn a_drive_through_an_idle_robot_with_nowhere_to_go_waits_until_it_moves() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-BI",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: None,
            },
        ));
        let (robot, idle) = (Uuid::new_v4(), Uuid::new_v4());
        // Idle at `M` and taking no drive itself, it found no wait node.
        let at_m = || RobotInput {
            serial_number: Some("R-2".to_owned()),
            capabilities: Capabilities::new(),
            ..input(idle, 10.0, 0.0, true)
        };
        core.wait_retry.insert(idle, u64::MAX);
        let alarm = |core: &FleetCore| {
            core.active_alarms()
                .find(|a| a.code.as_str() == ORDER_BEHIND_IDLE_CODE)
                .map(|a| (a.params.get("holders").cloned(), a.recovery))
        };

        for _ in 0..DEFAULT_DRIVE_STALL_TIMEOUT_MS / DEFAULT_TICK_DT_MS {
            let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), at_m()]);
            assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
            assert_eq!(alarm(&core), None, "within the limit");
        }
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), at_m()]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        assert_eq!(
            alarm(&core),
            Some((Some("R-2".to_owned()), AlarmRecovery::Auto)),
            "past the limit"
        );

        // It no longer waits for a wait node: the drive goes, and the alarm clears.
        core.wait_retry.clear();
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), at_m()]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, robot);
        assert_eq!(d.dispatches[0].spec.route, ["A", "M", "B"]);
        assert_eq!(alarm(&core), None);
    }

    /// What sets a drive held behind an idle robot apart, for
    /// [`take_back_case`].
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Case {
        Taken,
        Laden,
        Named,
        Unable,
        Early,
    }

    /// A drive from `A` to `B` held short of `M` by an idle robot there with
    /// nowhere to go and no way round it, as `case` sets it apart; when it is
    /// taken back, the drives the next tick sends, each with whether it is the
    /// one taken back, and the idle robot.
    fn take_back_case(case: Case) -> Option<(Vec<(Uuid, bool)>, Uuid)> {
        use probe_host_interface::{HostOrder, OrderIntent};
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-TB",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: None,
            },
        ));
        let (driver, idle) = (Uuid::new_v4(), Uuid::new_v4());
        let at_m = |available: bool| RobotInput {
            serial_number: Some("R-2".to_owned()),
            capabilities: if case == Case::Unable {
                Capabilities::new()
            } else {
                nav_caps()
            },
            ..input(idle, 10.0, 0.0, available)
        };
        // Not ready for work yet, the idle robot is passed over.
        let d = core.begin_tick(&[input(driver, 0.0, 0.0, true), at_m(false)]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, driver);
        let task = d.dispatches[0].task_uuid;
        core.confirm_dispatch(task, driver);
        // Held short of `M`, with no wait node for the idle robot there and
        // no way round it.
        core.clock.advance(DEFAULT_DRIVE_STALL_TIMEOUT_MS).unwrap();
        let since = if case == Case::Early {
            core.clock.sim_time_ms()
        } else {
            0
        };
        core.unpushed.insert(idle);
        core.node_waits.insert(
            driver,
            NodeWait {
                node: "M".to_owned(),
                holders: vec![idle],
                kind: WaitKind::Node,
            },
        );
        core.node_wait_since.insert(driver, ("M".to_owned(), since));
        core.no_way_round.insert(driver);
        match case {
            Case::Laden => {
                core.laden.insert(driver);
            }
            Case::Named => {
                let mission = core.mission_of_task(task).expect("a mission");
                core.named_missions.insert(mission);
            }
            _ => {}
        }
        let at_a = RobotInput {
            reported_executing: Some(task),
            ..input(driver, 0.0, 0.0, false)
        };
        let cancels = core.take_back_behind_idle(&[at_a.clone(), at_m(true)]);
        if cancels.is_empty() {
            return None;
        }
        assert_eq!(
            cancels.iter().map(|c| c.robot_id).collect::<Vec<_>>(),
            [driver]
        );
        let let_go = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: driver,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let d = core.begin_tick(&[
            RobotInput {
                task_events: vec![let_go],
                reported_executing: None,
                ..input(driver, 0.0, 0.0, true)
            },
            at_m(true),
        ]);
        Some(
            d.dispatches
                .iter()
                .map(|d| (d.robot_id, d.task_uuid == task))
                .collect::<Vec<_>>(),
        )
        .map(|sent| (sent, idle))
    }

    /// A drive held behind an idle robot with nowhere to go, past the
    /// drive-stall limit and with no way round, is taken back while nothing of
    /// its work is done, and goes to the idle robot, whose next work it was.
    /// One whose robot carries a payload, one an order named its robot for,
    /// one the idle robot cannot do, and one within the limit wait instead.
    /// See ADR-104.
    #[test]
    fn a_drive_held_behind_an_idle_robot_with_nowhere_to_go_is_taken_back() {
        let (sent, idle) = take_back_case(Case::Taken).expect("taken back");
        assert_eq!(sent, [(idle, true)], "the idle robot takes the drive");
        for case in [Case::Laden, Case::Named, Case::Unable, Case::Early] {
            assert!(take_back_case(case).is_none(), "{case:?} waits");
        }
    }

    /// A drive that can keep off an idle robot with no wait node to go to is
    /// routed round it, and one given to that robot itself is planned from
    /// where it stands. See ADR-104.
    #[test]
    fn a_drive_keeps_off_an_idle_robot_with_nowhere_to_go_where_it_can() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let move_to_b = |core: &mut FleetCore| {
            let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
            core.set_host(Box::new(host.clone()));
            host.submit(HostOrder::from_intent(
                "MES-KO",
                OrderIntent::Move {
                    destination: "B".to_owned(),
                    robot: None,
                },
            ));
        };
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
            node("U", 10.0, 10.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[
                two_way("AM", "A", "M"),
                two_way("MB", "M", "B"),
                two_way("AU", "A", "U"),
                two_way("UB", "U", "B"),
            ]
            .concat(),
        );
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        move_to_b(&mut core);
        let (robot, idle) = (Uuid::new_v4(), Uuid::new_v4());
        core.wait_retry.insert(idle, u64::MAX);
        let d = core.begin_tick(&[
            input(robot, 0.0, 0.0, true),
            RobotInput {
                capabilities: Capabilities::new(),
                ..input(idle, 10.0, 0.0, true)
            },
        ]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, robot);
        assert_eq!(d.dispatches[0].spec.route, ["A", "U", "B"], "round `M`");

        let mut core = core_with_world();
        move_to_b(&mut core);
        core.wait_retry.insert(idle, u64::MAX);
        let d = core.begin_tick(&[input(idle, 10.0, 0.0, true)]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].spec.route, ["M", "B"], "its own drive");
    }

    /// A drive sent round robots standing at `M` whose robot then has no way
    /// round, as one that stopped past the turn the way round took, is planned
    /// through `M` to wait behind them, not held for a route that never comes,
    /// and is no longer kept off `M`.
    #[test]
    fn a_drive_sent_round_with_no_way_round_left_goes_through() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-SR",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: None,
            },
        ));
        let robot = Uuid::new_v4();
        core.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        let task = core.missions()[0].dag().tasks()[0].id().as_uuid();
        core.reroutes
            .insert(task, std::iter::once("M".to_owned()).collect());

        let sent = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(sent.dispatches.len(), 1, "held for a way round");
        assert_eq!(sent.dispatches[0].spec.route, ["A", "M", "B"]);
        assert!(!core.reroutes.contains_key(&task));
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
        );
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

    /// Work no robot that can perform it has a way to raises the route alarm,
    /// though a robot that cannot perform it reaches its place: that robot's
    /// way is no way for the work. Left to the place's estimate, the work
    /// would wait for a robot that never takes it, without a word. Once a way
    /// opens, the capable robot takes it and the alarm goes. See ADR-109.
    #[test]
    fn work_no_capable_robot_reaches_raises_the_route_alarm() {
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let links = [graph.links().to_vec(), two_way("IB", "I", "B").to_vec()].concat();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones);
        core.set_overrides(Overrides::from_wire([
            ("link", "IB", false),
            ("link", "IB~r", false),
        ]));
        let task = Task::new("navigate")
            .with_target("B")
            .with_capability(capability::NAVIGATION)
            .with_capability(capability::MANIPULATION);
        let mission = Mission::new(MissionSpec::new("m"), TaskDag::new(vec![task]).unwrap());
        core.submit_mission(mission).unwrap();
        let reaching = input(Uuid::new_v4(), 0.0, 0.0, true);
        let mut capable = input(Uuid::new_v4(), 100.0, 0.0, true);
        capable.capabilities.add(capability::MANIPULATION);
        let alarm_up = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
        };

        for _ in 0..2 {
            let d = core.begin_tick(&[reaching.clone(), capable.clone()]);
            assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        }
        assert!(alarm_up(&core), "the work waits for a way, and says so");
        assert_eq!(core.missions().len(), 1, "the work is kept");

        core.set_overrides(Overrides::from_wire([
            ("link", "IB", true),
            ("link", "IB~r", true),
        ]));
        let d = core.begin_tick(&[reaching, capable.clone()]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, capable.robot_id);
        assert!(!alarm_up(&core));
    }

    /// Work no route reaches, waiting ahead in the queue, does not keep the
    /// robot it is given from work behind it that the robot can reach: the
    /// robot its drive is held back from is given the work behind, the same
    /// tick, and the work ahead waits with its alarm.
    #[test]
    fn work_no_route_reaches_does_not_keep_its_robot_from_work_behind() {
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let links = [graph.links().to_vec(), two_way("IB", "I", "B").to_vec()].concat();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones);
        core.set_overrides(Overrides::from_wire([
            ("link", "IB", false),
            ("link", "IB~r", false),
        ]));
        let (blocked, _) = nav_mission_to("I");
        let (reachable, reachable_task) = nav_mission_to("B");
        core.submit_mission(blocked).unwrap();
        core.submit_mission(reachable).unwrap();
        let robot = input(Uuid::new_v4(), 0.0, 0.0, true);

        let d = core.begin_tick(std::slice::from_ref(&robot));
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].task_uuid, reachable_task);
        assert_eq!(d.dispatches[0].robot_id, robot.robot_id);
        assert!(
            core.active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE),
            "the work ahead waits for a way, and says so"
        );
    }

    /// A robot holding a way out goes on once the robot asking moves only if
    /// every wait it stands in ends at that robot. A ring of waits the asking
    /// robot is not in stands as it is when it moves, though each robot in the
    /// ring is met twice on the walk; two waits that meet at one robot that
    /// waits for the asking robot both end there.
    #[test]
    fn a_holder_in_a_ring_of_waits_does_not_go_on() {
        let mut core = core_with_world();
        let [asking, holder, other, third] = [(); 4].map(|()| Uuid::new_v4());
        let wait = |holders: Vec<Uuid>| NodeWait {
            node: "M".into(),
            holders,
            kind: WaitKind::Node,
        };
        let progress = HashMap::new();

        core.node_waits_before.insert(holder, wait(vec![other]));
        core.node_waits_before.insert(other, wait(vec![holder]));
        assert!(!core.goes_on(holder, "B", asking, &progress), "a ring");

        core.node_waits_before
            .insert(holder, wait(vec![asking, other]));
        assert!(
            !core.goes_on(holder, "B", asking, &progress),
            "a ring beside"
        );

        core.node_waits_before
            .insert(holder, wait(vec![other, third]));
        core.node_waits_before.insert(other, wait(vec![asking]));
        core.node_waits_before.insert(third, wait(vec![other]));
        assert!(
            core.goes_on(holder, "B", asking, &progress),
            "two waits, one end"
        );

        core.node_waits_before.insert(holder, wait(vec![asking]));
        assert!(core.goes_on(holder, "B", asking, &progress));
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

    /// A ledger order handed on again is the order the core already holds:
    /// taken in once, and never refused over its own id. One restored and still
    /// waiting for the fleet to be ready is not refused `FleetNotReady` either,
    /// as a fresh order would be.
    #[test]
    fn a_ledger_order_handed_on_again_is_taken_in_once() {
        use probe_host_interface::HostOrder;

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let minted = Uuid::new_v4();
        let order = || HostOrder::new("MES-AGAIN", "M", "B", "pallet").with_order_id(minted);
        core.restore(FleetPersistSnapshot {
            received: vec![(OrderSource::OrderSimulator, order())],
            ..FleetPersistSnapshot::default()
        });
        host.submit(order());
        core.begin_tick(&[]);
        assert!(host.status_of("MES-AGAIN").is_none(), "waits, not refused");

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        host.submit(order());
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        assert_eq!(core.orders().len(), 1, "taken in once");
        let report = host
            .status_of("MES-AGAIN")
            .expect("the verdict is reported");
        assert_eq!(report.order_id, minted);
        assert_eq!(report.state, HostOrderState::Processing);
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
    pub(super) fn with_serial(mut input: RobotInput, serial: &str) -> RobotInput {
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
            wait_models: Vec::new(),
            ..node(id, x, y)
        }
    }

    /// A line SL(-10,sp)—A(0)—M(10)—B(20)—SR(30,sp): a robot at A parks at SL,
    /// one at B parks at SR (each its nearer service point). No zones, so the
    /// dispatch is not gated by traffic — the assertions are about pins, not hops.
    pub(super) fn core_with_service_points() -> FleetCore {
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

    /// The first of an order's missions to fail before the fleet restarts is
    /// still why the order ended once its last one ends after the restart: no
    /// robot reports why another robot's mission ended, so the ledger keeps it.
    #[test]
    fn why_an_order_began_to_fail_is_kept_across_a_restart() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut before = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        before.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-2",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned(), "AMR-2".to_owned()],
            },
        ));
        let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
        let at = |robot: Uuid, x: f64, serial: &str, task_events: Vec<RobotTaskEvent>| {
            with_serial(
                RobotInput {
                    task_events,
                    ..input(robot, x, 0.0, true)
                },
                serial,
            )
        };
        let d = before.begin_tick(&[at(r1, 0.0, "AMR-1", vec![]), at(r2, 20.0, "AMR-2", vec![])]);
        for sent in &d.dispatches {
            before.confirm_dispatch(sent.task_uuid, sent.robot_id);
        }
        before.finish_tick();
        let nav = d
            .dispatches
            .iter()
            .find(|sent| sent.robot_id == r1)
            .expect("AMR-1 sent")
            .task_uuid;
        let failed = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: r1,
                task_id: nav,
            },
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: r1,
                task_id: nav,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            },
        ];
        before.begin_tick(&[at(r1, 0.0, "AMR-1", failed), at(r2, 20.0, "AMR-2", vec![])]);
        before.finish_tick();
        assert!(
            !order_state(&before, "SW-2").is_terminal(),
            "AMR-2 updates on"
        );
        let left = before
            .mission_robot
            .iter()
            .find_map(|(mission, robot)| (*robot == r2).then_some(*mission))
            .expect("AMR-2's mission");

        let mut core = core_with_service_points();
        core.set_host(Box::new(host.clone()));
        core.restore(through_the_ledger(&before, &[]));
        core.cancel_mission(left.as_uuid()).expect("cancelled");
        core.begin_tick(&[at(r2, 20.0, "AMR-2", vec![])]);
        core.finish_tick();
        let report = host.status_of("SW-2").expect("a report");
        assert!(
            !matches!(
                report.state,
                HostOrderState::Received | HostOrderState::Processing
            ),
            "{:?}",
            report.state
        );
        assert_eq!(report.end_reason, Some(HostEndReason::TaskFailed));
    }

    /// A robot held at service point SL for release `rel-9`, its hold task
    /// dispatched and confirmed. Returns the core, the robot, the hold task and the
    /// ticks' readiness signals so far.
    pub(super) fn held_for_update() -> (FleetCore, Uuid, Uuid, Vec<UpdateReadySignal>) {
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

    pub(super) fn at_service_point(robot: Uuid) -> RobotInput {
        with_serial(input(robot, -10.0, 0.0, false), "AMR-1")
    }

    pub(super) fn alarm_on(core: &FleetCore, alarm: &str, robot: Uuid) -> bool {
        core.active_alarms()
            .any(|a| a.code.as_str() == alarm && a.source == robot.to_string())
    }

    /// Ticks `n` times with the robot standing at its service point, returning
    /// every readiness signal the ticks sent.
    pub(super) fn hold_ticks(
        core: &mut FleetCore,
        robot: Uuid,
        n: usize,
    ) -> Vec<UpdateReadySignal> {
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

    /// A move of the fleet's own is the robot's it was sent to, though no
    /// mission pins it: a robot whose answer to a wait move comes a tick late,
    /// in the tick the move is offered again, keeps the route taken for it.
    /// Told the move was not its own, the robot would drive what it was let on
    /// and stand there for good with no route to be let further.
    #[test]
    fn a_move_answered_late_keeps_its_route() {
        let mut core = core_with_world();
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let task = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task,
                node: "B".to_owned(),
                accepted: false,
                keeps_off_ends: false,
            },
        );
        core.take_route(
            robot,
            task,
            vec!["A".to_owned(), "B".to_owned()],
            (0.0, 0.0),
        );
        assert!(core.drives_task(task, robot), "sent, not yet answered");
        core.confirm_dispatch(task, robot);
        // What the runtime does with a dispatch whose answer has come.
        for asked in [robot, other] {
            if !core.drives_task(task, asked) {
                core.dispatch_not_taken(task, asked);
            }
        }
        assert!(core.routes.contains_key(&robot), "the route is kept");
        assert!(!core.drives_task(task, other));
        assert!(!core.drives_task(Uuid::new_v4(), robot));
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

    /// A robot that reports its progress only on its state report still leaves
    /// each task's start and end in the history, once each, as a robot sending
    /// task events would: the ops history and the day's throughput count tasks
    /// by these events.
    #[test]
    fn a_task_read_off_a_state_report_is_noted_started_and_completed_once() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let first = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("A");
        let first_id = first.id();
        let second = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("B")
            .with_dependency(first_id);
        let second_id = second.id();
        let mission = Mission::new(
            MissionSpec::new("two legs"),
            TaskDag::new(vec![first, second]).unwrap(),
        );
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let noted = |core: &FleetCore, kind: &str, task: TaskId| {
            core.event_log()
                .events()
                .iter()
                .filter(|e| match e {
                    ProbeEvent::TaskStarted { task_id, .. }
                    | ProbeEvent::TaskCompleted { task_id, .. } => {
                        ProbeEvent::type_name(e) == kind && *task_id == task.to_string()
                    }
                    _ => false,
                })
                .count()
        };

        // On the first leg.
        let mut on_first = input(robot, 0.0, 0.0, false);
        on_first.reported_task = Some(first_id.as_uuid());
        on_first.reported_mission = Some(mission_uuid);
        core.begin_tick(&[on_first.clone()]);
        core.begin_tick(&[on_first]);
        assert_eq!(
            noted(&core, "TaskStarted", first_id),
            1,
            "started once, not per report"
        );
        assert_eq!(noted(&core, "TaskCompleted", first_id), 0);

        // The first leg done, the second finished before the fleet heard it run.
        let mut done = input(robot, 0.0, 0.0, false);
        done.reported_completed = vec![first_id.as_uuid(), second_id.as_uuid()];
        done.reported_mission = Some(mission_uuid);
        core.begin_tick(&[done.clone()]);
        core.begin_tick(&[done]);
        assert_eq!(noted(&core, "TaskStarted", first_id), 1);
        assert_eq!(noted(&core, "TaskCompleted", first_id), 1, "completed once");
        assert_eq!(
            noted(&core, "TaskStarted", second_id),
            1,
            "a task never seen running is noted started before it is noted done"
        );
        assert_eq!(noted(&core, "TaskCompleted", second_id), 1);

        // A robot that also sends task events, for a task its report moved
        // already, adds none.
        let third = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("C");
        let third_id = third.id();
        let mission = Mission::new(
            MissionSpec::new("one leg"),
            TaskDag::new(vec![third]).unwrap(),
        );
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let mut on_third = input(robot, 0.0, 0.0, false);
        on_third.reported_task = Some(third_id.as_uuid());
        on_third.reported_mission = Some(mission_uuid);
        core.begin_tick(&[on_third]);
        let event_of = |started: bool| {
            let (robot_id, task_id) = (robot, third_id.as_uuid());
            if started {
                RobotTaskEvent::TaskStarted { robot_id, task_id }
            } else {
                RobotTaskEvent::TaskCompleted { robot_id, task_id }
            }
        };
        core.apply_robot_event(&event_of(true));
        assert_eq!(
            noted(&core, "TaskStarted", third_id),
            1,
            "the event adds no second start"
        );
        core.apply_robot_event(&event_of(false));
        let mut done = input(robot, 0.0, 0.0, false);
        done.reported_completed = vec![third_id.as_uuid()];
        core.begin_tick(&[done]);
        assert_eq!(
            noted(&core, "TaskCompleted", third_id),
            1,
            "nor the report a second end"
        );
    }

    /// A task event the task cannot take — a start for a task already ended, an
    /// end for one not yet running — notes nothing: the history keeps each task's
    /// start and end once, in order, whichever of the robot's two ways of
    /// telling comes first.
    #[test]
    fn a_task_event_the_task_cannot_take_notes_nothing() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let first = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("A");
        let first_id = first.id();
        let second = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("B")
            .with_dependency(first_id);
        let second_id = second.id();
        let mission = Mission::new(
            MissionSpec::new("two legs"),
            TaskDag::new(vec![first, second]).unwrap(),
        );
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let noted = |core: &FleetCore, kind: &str, task: TaskId| {
            core.event_log()
                .events()
                .iter()
                .filter(|e| match e {
                    ProbeEvent::TaskStarted { task_id, .. }
                    | ProbeEvent::TaskCompleted { task_id, .. } => {
                        ProbeEvent::type_name(e) == kind && *task_id == task.to_string()
                    }
                    _ => false,
                })
                .count()
        };

        // An end for a task the fleet has not seen running, then the report of it.
        core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: first_id.as_uuid(),
        });
        let mut done = input(robot, 0.0, 0.0, false);
        done.reported_completed = vec![first_id.as_uuid()];
        done.reported_mission = Some(mission_uuid);
        core.begin_tick(&[done]);
        assert_eq!(noted(&core, "TaskStarted", first_id), 1);
        assert_eq!(
            noted(&core, "TaskCompleted", first_id),
            1,
            "the end the task could not take is noted by the report alone"
        );

        // A start that comes in after the report ended the task.
        let mut done = input(robot, 0.0, 0.0, false);
        done.reported_completed = vec![first_id.as_uuid(), second_id.as_uuid()];
        done.reported_mission = Some(mission_uuid);
        core.begin_tick(&[done]);
        core.apply_robot_event(&RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: second_id.as_uuid(),
        });
        assert_eq!(
            noted(&core, "TaskStarted", second_id),
            1,
            "a start late after the end adds none"
        );
        assert_eq!(noted(&core, "TaskCompleted", second_id), 1);
    }

    /// An end that comes before its start, for a task out with its robot, is
    /// noted after a start of its own: the late start and the report of the end
    /// add nothing, so the history has the task's start and end once, in order.
    #[test]
    fn an_end_ahead_of_its_start_is_noted_with_its_start() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("M");
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut ended = input(robot, 0.0, 0.0, true);
        ended.task_events = vec![RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: task,
        }];
        core.begin_tick(&[ended]);
        core.finish_tick();
        let mut late = input(robot, 0.0, 0.0, true);
        late.task_events = vec![RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: task,
        }];
        late.reported_completed = vec![task];
        late.reported_mission = Some(mission_uuid);
        core.begin_tick(&[late]);

        let task_id = task.to_string();
        let kinds: Vec<&str> = core
            .event_log()
            .events()
            .iter()
            .filter(|e| match e {
                ProbeEvent::TaskStarted { task_id: t, .. }
                | ProbeEvent::TaskCompleted { task_id: t, .. } => *t == task_id,
                _ => false,
            })
            .map(ProbeEvent::type_name)
            .collect();
        assert_eq!(kinds, ["TaskStarted", "TaskCompleted"]);
    }

    /// What a restart reads back: the unfinished rows `core` would write to the
    /// ledger, through JSON text as the database stores them, shaped the way the
    /// ledger restore shapes them.
    pub(super) fn through_the_ledger(
        core: &FleetCore,
        inputs: &[RobotInput],
    ) -> FleetPersistSnapshot {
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
        let (mut snapshot, unreadable) = FleetPersistSnapshot::from_stored(rows);
        assert!(unreadable.is_empty(), "every row reads back");
        snapshot.fleet_state = core
            .fleet_state_rows()
            .into_iter()
            .map(|mut row| {
                row.body = serde_json::from_str(&row.body.to_string()).unwrap();
                row
            })
            .collect();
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

    /// A robot the fleet moved aside to a wait node, still driving there when
    /// the fleet restarts, is on the fleet's own move afterwards too: not a
    /// stranger's task held for a person, and its route is held again, so
    /// traffic holds the way it drives.
    #[test]
    fn a_robot_on_the_fleets_wait_move_keeps_it_across_a_restart() {
        let (mut before, going) = on_its_way(push_core(), "B");
        let idle = Uuid::new_v4();
        let d = before.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
        let aside = d
            .dispatches
            .iter()
            .find(|d| d.robot_id == idle)
            .expect("moved aside")
            .task_uuid;
        before.confirm_dispatch(aside, idle);
        let driving = RobotInput {
            reported_task: Some(aside),
            reported_executing: Some(aside),
            ..input(idle, 10.0, 0.0, false)
        };
        before.begin_tick(&[input(going, 0.0, 0.0, false), driving.clone()]);
        let route = before.routes.get(&idle).cloned();
        assert!(route.is_some(), "the move holds a route");

        let mut core = push_core();
        core.restore(through_the_ledger(&before, &[]));
        core.begin_tick(&[driving]);
        assert_eq!(task_mismatch(&core, idle), None);
        assert!(core.wait_moves.get(&idle).is_some_and(|m| m.task == aside));
        assert_eq!(core.routes.get(&idle).cloned(), route);
    }

    /// A robot on its way to charge when the fleet restarts keeps its charge
    /// cycle: the charger is held for it again, the robot is not taken for one
    /// on a stranger's task, and on arriving it charges.
    #[test]
    fn a_robot_on_its_way_to_charge_keeps_its_cycle_across_a_restart() {
        let mut before = charge_core();
        let robot = Uuid::new_v4();
        let d = before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        let nav = d.dispatches[0].task_uuid;
        before.confirm_dispatch(nav, robot);
        let driving = RobotInput {
            reported_task: Some(nav),
            reported_executing: Some(nav),
            ..charge_input(robot, 5.0, 0.0, false, 0.2, vec![])
        };
        before.begin_tick(std::slice::from_ref(&driving));

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
        core.begin_tick(&[driving]);
        assert_eq!(task_mismatch(&core, robot), None);
        assert!(core.routes.contains_key(&robot), "its way is held again");

        let arrived = charge_input(
            robot,
            20.0,
            0.0,
            false,
            0.2,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: nav,
            }],
        );
        core.begin_tick(&[arrived]);
        assert_eq!(
            core.charge_assignments.get(&robot).map(|a| a.stage),
            Some(ChargeStage::Docking)
        );
        assert_eq!(dock_status(&core), ChargerStatus::Charging);
    }

    /// A robot sent to charge in the tick before the fleet restarts, standing
    /// at the start of its way with only the release its dispatch carried, is
    /// let drive further by the new run.
    #[test]
    fn a_robot_sent_to_charge_just_before_a_restart_is_let_drive_after_it() {
        let mut before = charge_core();
        let robot = Uuid::new_v4();
        let at = |x, available| {
            handed_over(
                charge_input(robot, x, 0.0, available, 0.2, vec![]),
                ROUTE_WINDOW_CONTRACT,
                &[],
            )
        };
        let d = before.begin_tick(&[at(0.0, true)]);
        let nav = d.dispatches[0].task_uuid;
        let first = d.dispatches[0].spec.released_until;
        assert_eq!(first, Some(0), "let go at first only at where it stands");
        before.confirm_dispatch(nav, robot);
        before.finish_tick();
        let standing = RobotInput {
            reported_task: Some(nav),
            reported_executing: Some(nav),
            route_next: Some(0),
            released_until: Some(0),
            ..at(0.0, false)
        };

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        let mut let_on = Vec::new();
        for _ in 0..10 {
            let d = core.begin_tick(std::slice::from_ref(&standing));
            core.finish_tick();
            let_on.extend(d.interrupts.into_iter().filter(
                |i| matches!(i.interrupt, Interrupt::Release { task_id, .. } if task_id == nav),
            ));
        }
        assert!(core.releases.contains_key(&robot), "its release taken up");
        assert!(!let_on.is_empty(), "let drive further");
    }

    /// A robot that drives by releases, on its way to charge when the fleet
    /// restarts, has what it holds of its way taken up again as its release:
    /// with none, the fleet would never let it drive further, and it would
    /// stand short of its charger until its battery ran out.
    #[test]
    fn a_robot_driving_by_releases_to_charge_has_its_release_taken_up_across_a_restart() {
        let mut before = charge_core();
        let robot = Uuid::new_v4();
        let at = |x, available| {
            handed_over(
                charge_input(robot, x, 0.0, available, 0.2, vec![]),
                ROUTE_WINDOW_CONTRACT,
                &[],
            )
        };
        let d = before.begin_tick(&[at(0.0, true)]);
        let nav = d.dispatches[0].task_uuid;
        before.confirm_dispatch(nav, robot);
        let released = before.releases.get(&robot).cloned().expect("let drive");
        let driving = RobotInput {
            reported_task: Some(nav),
            reported_executing: Some(nav),
            route_next: Some(1),
            released_until: Some(released.until),
            paused: true,
            ..at(0.0, false)
        };
        before.begin_tick(std::slice::from_ref(&driving));

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        core.begin_tick(std::slice::from_ref(&driving));
        core.finish_tick();
        core.begin_tick(std::slice::from_ref(&driving));
        let taken = core.releases.get(&robot).expect("its release taken up");
        assert_eq!(
            (taken.task, taken.attempt),
            (released.task, released.attempt)
        );
    }

    /// A robot that reports in full, driving by releases to charge when the
    /// fleet restarts, keeps the drive it holds: the first report after the
    /// restart takes its kept route and release back under the drive's own id,
    /// not sends the drive again as one driven with no route.
    #[test]
    fn a_full_report_driving_to_charge_keeps_its_drive_across_a_restart() {
        let mut before = charge_core();
        let robot = Uuid::new_v4();
        let at = |x, available| {
            let mut input = handed_over(
                charge_input(robot, x, 0.0, available, 0.2, vec![]),
                ROUTE_WINDOW_CONTRACT,
                &[],
            );
            input.capabilities.add(capability::FULL_FIDELITY_STATE);
            input
        };
        let d = before.begin_tick(&[at(0.0, true)]);
        let nav = d.dispatches[0].task_uuid;
        before.confirm_dispatch(nav, robot);
        let released = before.releases.get(&robot).cloned().expect("let drive");
        let driving = RobotInput {
            reported_task: Some(nav),
            reported_executing: Some(nav),
            route_next: Some(1),
            released_until: Some(released.until),
            ..at(0.0, false)
        };
        before.begin_tick(std::slice::from_ref(&driving));

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        let mut sent = Vec::new();
        for _ in 0..3 {
            sent.extend(core.begin_tick(std::slice::from_ref(&driving)).dispatches);
            core.finish_tick();
        }
        assert!(!sent.iter().any(|d| d.robot_id == robot), "{sent:?}");
        assert_eq!(core.releases.get(&robot).map(|r| r.task), Some(nav));
    }

    /// A fleet restarted again before the robot on its wait move reported to
    /// it writes the route it read back to the ledger again: the run after it
    /// holds the way the robot was sent, not one planned anew from where the
    /// robot stands, which may cross other zones than the robot was let into.
    #[test]
    fn a_kept_route_outlasts_a_second_restart_before_the_robot_reports() {
        let (mut before, going) = on_its_way(push_core(), "B");
        let idle = Uuid::new_v4();
        let d = before.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
        let aside = d
            .dispatches
            .iter()
            .find(|d| d.robot_id == idle)
            .expect("moved aside")
            .task_uuid;
        before.confirm_dispatch(aside, idle);
        let driving = RobotInput {
            reported_task: Some(aside),
            reported_executing: Some(aside),
            ..input(idle, 10.0, 0.0, false)
        };
        before.begin_tick(&[input(going, 0.0, 0.0, false), driving.clone()]);
        let route = before
            .routes
            .get(&idle)
            .cloned()
            .expect("the move holds a route");

        let mut between = push_core();
        between.restore(through_the_ledger(&before, &[]));
        between.begin_tick(&[]);
        between.finish_tick();
        let kept = between
            .fleet_state_rows()
            .into_iter()
            .find(|row| row.robot_id == idle && row.kind == "own_move")
            .and_then(|row| row.body.get("route").cloned());
        assert_eq!(kept, Some(serde_json::json!([aside, route])));

        let mut core = push_core();
        core.restore(through_the_ledger(&between, &[]));
        core.begin_tick(&[driving]);
        assert_eq!(core.routes.get(&idle), Some(&route));
    }

    /// A restart reads back the fleet's own moves of robots that never come
    /// back, as robots of an earlier run the fleet no longer has: a charge trip
    /// and a move to a wait node. They hold a stop and a world swap until the
    /// claim window after the hand-over has passed with no word from either
    /// robot; then they are let go, the charger with them. A robot heard within
    /// the window keeps its move.
    #[test]
    fn own_moves_a_restart_read_back_for_robots_not_heard_are_let_go_after_the_claim_window() {
        let (charging, waiting, back) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut before = charge_core();
        before.begin_tick(&[charge_input(charging, 0.0, 0.0, true, 0.2, vec![])]);
        assert!(before.charge_assignments.contains_key(&charging));
        for robot in [waiting, back] {
            before.wait_moves.insert(
                robot,
                ParkMove {
                    task: Uuid::new_v4(),
                    node: "B".to_owned(),
                    accepted: true,
                    keeps_off_ends: false,
                },
            );
        }

        let mut core = charge_core();
        core.set_claim_window_ms(10 * DEFAULT_TICK_DT_MS);
        core.await_handover();
        core.restore(through_the_ledger(&before, &[]));
        core.end_handover();
        core.begin_stop(false);
        let registered = RobotInput {
            heard: false,
            ..input(waiting, 0.0, 0.0, false)
        };
        let heard = [input(back, 10.0, 0.0, false), registered];
        core.begin_tick(&heard);
        core.finish_tick();
        assert!(!core.stop_drained(), "held within the window");
        for _ in 0..10 {
            core.begin_tick(&heard);
            core.finish_tick();
        }
        assert!(!core.charge_assignments.contains_key(&charging));
        assert!(!core.wait_moves.contains_key(&waiting));
        assert!(
            core.wait_moves.contains_key(&back),
            "a robot heard keeps its move"
        );
        core.wait_moves.remove(&back);
        assert!(
            core.swap_blockers().is_empty(),
            "{:?}",
            core.swap_blockers()
        );
        assert!(core.stop_drained());
        assert!(
            core.fleet_state_rows()
                .iter()
                .all(|row| row.robot_id != charging && row.robot_id != waiting),
            "nor are they written back"
        );
    }

    /// A robot told to stop charging just before the fleet restarts, whose
    /// answer the restart lost, has its charger let go once the stop's bound
    /// runs out after the restart, as it would have without one.
    #[test]
    fn a_stopped_charge_whose_answer_a_restart_lost_lets_the_charger_go() {
        let robot = Uuid::new_v4();
        let mut before = charge_core();
        before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        before
            .charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::Charging;
        let full = charge_input(robot, 20.0, 0.0, false, 0.95, vec![]);
        before.begin_tick(std::slice::from_ref(&full));
        assert_eq!(
            before.charge_assignments[&robot].stage,
            ChargeStage::Releasing
        );

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        assert_eq!(
            core.charge_assignments.get(&robot).map(|a| a.stage),
            Some(ChargeStage::Releasing)
        );
        for _ in 0..(HANDSHAKE_STOP_MARGIN_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&full));
        }
        assert!(
            core.charge_assignments.contains_key(&robot),
            "within the bound"
        );
        core.begin_tick(std::slice::from_ref(&full));
        assert!(
            !core.charge_assignments.contains_key(&robot),
            "let go past the bound"
        );
    }

    /// [`charging_at_direct_charger`] with the robot told to stop charging
    /// now, its charge high enough that it is not sent again.
    fn releasing_at_direct_charger() -> (FleetCore, Uuid, Uuid) {
        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let charge = charging_at_direct_charger(&mut core, robot);
        let now = core.clock.sim_time_ms();
        let cycle = core
            .charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle");
        cycle.stage = ChargeStage::Releasing;
        cycle.releasing_since_ms = Some(now);
        (core, robot, charge.task_id)
    }

    /// A robot told to stop charging at a charger it works over its own PIO,
    /// heard on neither of the cycle's tasks, is through with the stop: the
    /// charger is let go within the margin, not after the protocol's longest
    /// pass, which only a robot still running the charge can need.
    #[test]
    fn a_robot_off_its_charge_lets_the_charger_go_within_the_margin() {
        let (mut core, robot, _) = releasing_at_direct_charger();
        let bound_ms = core.charge_assignments[&robot]
            .step
            .as_ref()
            .and_then(|step| step.protocol.as_ref())
            .map(|p| p.body.longest_pass_s() * 1000)
            .expect("the charger runs a protocol");
        assert!(bound_ms > 0);
        let off = fitted_input(robot, 20.0, 0.0, false, 0.95, vec![]);
        for _ in 0..=(HANDSHAKE_STOP_MARGIN_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&off));
        }
        assert!(!core.charge_assignments.contains_key(&robot));

        let (mut core, robot, charge_task) = releasing_at_direct_charger();
        let on_it = RobotInput {
            reported_task: Some(charge_task),
            reported_executing: Some(charge_task),
            ..fitted_input(robot, 20.0, 0.0, false, 0.95, vec![])
        };
        for _ in 0..=(HANDSHAKE_STOP_MARGIN_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&on_it));
        }
        assert!(
            core.charge_assignments.contains_key(&robot),
            "a robot still running the charge has the protocol's pass"
        );
        for _ in 0..=(bound_ms / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&on_it));
        }
        assert!(!core.charge_assignments.contains_key(&robot));
    }

    /// The charge task of a cycle let go with no answer is no mission's task:
    /// its late start and completion surface as no task event.
    #[test]
    fn a_late_answer_to_a_charge_let_go_surfaces_as_no_task_event() {
        let (mut core, robot, charge_task) = releasing_at_direct_charger();
        let off = fitted_input(robot, 20.0, 0.0, false, 0.95, vec![]);
        for _ in 0..=(HANDSHAKE_STOP_MARGIN_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&off));
        }
        assert!(!core.charge_assignments.contains_key(&robot));
        let task_events = |core: &FleetCore| {
            core.event_log()
                .events()
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        ProbeEvent::TaskStarted { .. } | ProbeEvent::TaskCompleted { .. }
                    )
                })
                .count()
        };
        let before = task_events(&core);
        let mut late = off.clone();
        late.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: charge_task,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: charge_task,
            },
        ];
        core.begin_tick(std::slice::from_ref(&late));
        core.finish_tick();
        assert_eq!(task_events(&core), before);
    }

    /// A robot told to let its work go to give way, answering only after the
    /// fleet restarted, is giving way: its answer is not the work failing,
    /// and it is moved to the wait node it was to give way at.
    #[test]
    fn a_cancel_to_give_way_answered_after_a_restart_is_not_a_failure() {
        let robot = Uuid::new_v4();
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-YIELD");
        let work = before
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        before.confirm_dispatch(work, robot);
        let on_it = RobotInput {
            reported_task: Some(work),
            reported_executing: Some(work),
            ..input(robot, 0.0, 0.0, false)
        };
        before.begin_tick(std::slice::from_ref(&on_it));
        before.yield_cancels.insert(
            work,
            GiveWay {
                node: "B".to_owned(),
                off: BTreeSet::new(),
            },
        );

        let mut core = core_with_world();
        core.restore(through_the_ledger(&before, &[]));
        let attempt = core.find_task_mut(work).unwrap().attempt();
        core.begin_tick(&[RobotInput {
            task_events: vec![RobotTaskEvent::TaskFailed {
                robot_id: robot,
                task_id: work,
                attempt,
                error: probe_fleet_interface::CANCELLED.to_owned(),
                door: None,
                handshake: None,
            }],
            ..input(robot, 0.0, 0.0, false)
        }]);
        assert_eq!(core.missions()[0].state(), MissionState::Running);
        assert_eq!(core.giving_way.get(&robot), Some(&work));
        assert!(core.wait_moves.get(&robot).is_some_and(|m| m.node == "B"));
    }

    /// The cancels out on the fleet's own moves outlive a restart as those on
    /// work do: a charge trip sent round, answering after the fleet restarted,
    /// keeps its charger and fails no charge.
    #[test]
    fn a_cancel_out_on_a_charge_trip_outlives_a_restart() {
        let robot = Uuid::new_v4();
        let mut before = charge_core();
        before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        before.finish_tick();
        let cycle = before
            .charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle");
        cycle.stage = ChargeStage::EnRoute;
        let trip = cycle.nav_task;
        before.reroute_cancels.insert(trip, BTreeSet::new());
        before.switched_off_cancels.insert(trip);

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        assert!(
            core.reroute_cancels.contains_key(&trip) && core.switched_off_cancels.contains(&trip),
            "the cancels out on the trip come back"
        );
        core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            false,
            0.2,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: trip,
                error: probe_fleet_interface::CANCELLED.to_owned(),
                handshake: None,
                attempt: 0,
            }],
        )]);
        core.finish_tick();
        assert!(
            !core.failed_charges.contains_key(&robot),
            "no failed charge"
        );
        assert!(
            core.charge_assignments.contains_key(&robot),
            "it keeps its charger"
        );
    }

    /// A cancel out when the fleet stopped may never have reached its robot:
    /// the word that it was not delivered went with the run. Restored, it goes
    /// out once more as the robot is heard, so a robot still on the task does
    /// not leave the cancel out for good, keeping the fleet from judging the
    /// robot again. Once sent, it is not sent a third time.
    #[test]
    fn a_cancel_out_restored_goes_out_again_once_its_robot_is_heard() {
        let robot = Uuid::new_v4();
        let mut before = charge_core();
        before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        before.finish_tick();
        let cycle = before
            .charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle");
        cycle.stage = ChargeStage::EnRoute;
        let trip = cycle.nav_task;
        before.reroute_cancels.insert(trip, BTreeSet::new());

        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        let cancels = |decision: &TickDecision| {
            decision
                .interrupts
                .iter()
                .filter(|i| {
                    i.robot_id == robot
                        && matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == trip)
                })
                .count()
        };
        let on_the_trip = || RobotInput {
            reported_task: Some(trip),
            reported_executing: Some(trip),
            run_state: RobotRunState::Navigating,
            ..charge_input(robot, 0.0, 0.0, false, 0.2, vec![])
        };
        let registered = RobotInput {
            heard: false,
            ..charge_input(robot, 0.0, 0.0, false, 0.2, vec![])
        };
        let unheard = core.begin_tick(&[registered]);
        core.finish_tick();
        assert_eq!(cancels(&unheard), 0, "{:?}", unheard.interrupts);
        let first = core.begin_tick(&[on_the_trip()]);
        core.finish_tick();
        assert_eq!(cancels(&first), 1, "{:?}", first.interrupts);
        assert!(core.cancel_out(trip), "still out until answered");
        let second = core.begin_tick(&[on_the_trip()]);
        core.finish_tick();
        assert_eq!(cancels(&second), 0, "{:?}", second.interrupts);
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

    // ── Traffic step timing ─────────────────────────────────────────────────

    /// A tick on a world times each part of the traffic step once, for a
    /// tick report to show which part a slow `core.traffic` spends its time in.
    #[test]
    fn a_tick_times_each_part_of_the_traffic_step() {
        let times = Arc::new(TickTimes::new(std::time::Duration::from_millis(200)));
        let mut core = core_with_world();
        core.set_tick_times(Arc::clone(&times));
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        for phase in [
            Phase::Traffic,
            Phase::TrafficProgress,
            Phase::TrafficRequests,
            Phase::TrafficTurns,
            Phase::TrafficVerdicts,
            Phase::TrafficShadowPause,
            Phase::SpeedCap,
            Phase::TrafficReassert,
            Phase::TrafficRings,
            Phase::TrafficStalls,
        ] {
            assert_eq!(times.summary(phase).ticks, 1, "{}", phase.name());
        }
    }

    /// A tick times the parts of the core outside its named steps once each, so a
    /// slow `core` the named steps do not add up to shows where the rest goes.
    #[test]
    fn a_tick_times_the_core_outside_its_named_steps() {
        let times = Arc::new(TickTimes::new(std::time::Duration::from_millis(200)));
        let mut core = core_with_world();
        core.set_tick_times(Arc::clone(&times));
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        for phase in [
            Phase::CoreReports,
            Phase::ReportsHandover,
            Phase::ReportsReconcile,
            Phase::ReportsAlarms,
            Phase::ReportsPlaces,
            Phase::CoreOrders,
            Phase::CoreEvents,
            Phase::CoreRoutes,
            Phase::CoreAfter,
        ] {
            assert_eq!(times.summary(phase).ticks, 1, "{}", phase.name());
        }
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

    pub(super) fn sent_to(decision: &TickDecision, robot: Uuid, kind: &Interrupt) -> bool {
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
        assert_eq!(routes_judged(&core), 1, "the route taken back");
        assert!(sent_to(&recovered, robot, &Interrupt::Resume));
        let resumes = recovered
            .interrupts
            .iter()
            .filter(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume)
            .count();
        assert_eq!(resumes, 1, "one Resume, not one per way it was let go");
        assert!(!core.paused.contains(&robot));
    }

    /// A robot that drives by releases, held for want of a route while it was
    /// lost, is resumed once it is routed again and stands within a release:
    /// traffic neither pauses nor resumes such a robot, so no other edge would
    /// let it go. See ADR-103.
    #[test]
    fn a_robot_driving_by_releases_held_for_want_of_a_route_is_let_go() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = held_for_want_of_a_route(robot);
        let mut found = handed_over(
            driving(robot, x_of(&route[0]), task),
            ROUTE_WINDOW_CONTRACT,
            &[],
        );
        found.paused = true;
        found.route_next = Some(1);
        found.released_until = Some(0);
        found.reported_executing = Some(task);

        let mut resumes = 0;
        for _ in 0..3 {
            let d = core.begin_tick(std::slice::from_ref(&found));
            resumes += d
                .interrupts
                .iter()
                .filter(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume)
                .count();
        }

        assert!(core.route_of(robot).is_some(), "routed again");
        assert_eq!(resumes, 1, "resumed once");
        assert!(!core.paused.contains(&robot));
    }

    /// A Resume lost on its way to a robot that drives by releases is sent
    /// again on the next tick. See ADR-103.
    #[test]
    fn a_lost_resume_to_a_robot_driving_by_releases_is_sent_again() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = held_for_want_of_a_route(robot);
        let mut found = handed_over(
            driving(robot, x_of(&route[0]), task),
            ROUTE_WINDOW_CONTRACT,
            &[],
        );
        found.paused = true;
        found.route_next = Some(1);
        found.released_until = Some(0);
        found.reported_executing = Some(task);
        assert!(sent_to(
            &core.begin_tick(std::slice::from_ref(&found)),
            robot,
            &Interrupt::Resume
        ));
        core.interrupt_undelivered(robot, &Interrupt::Resume);
        assert!(sent_to(
            &core.begin_tick(std::slice::from_ref(&found)),
            robot,
            &Interrupt::Resume
        ));
    }

    /// A drive to a node keeps the route planned for it, so a restart takes
    /// back the route the robot drives. A drive routed again from where its
    /// robot stands, with none recorded, takes up a release index past the new
    /// route's end as the whole route, never past it.
    #[test]
    fn a_release_taken_back_never_reaches_past_the_route() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = restarted_while_driving(robot);
        assert_eq!(route, ["A", "M"]);
        assert_eq!(core.find_task_mut(task).unwrap().route(), route.as_slice());
        core.find_task_mut(task).unwrap().record_route(Vec::new());
        let mut on_the_way = handed_over(driving(robot, 5.0, task), ROUTE_WINDOW_CONTRACT, &[]);
        on_the_way.route_next = Some(1);
        on_the_way.released_until = Some(1);
        on_the_way.reported_executing = Some(task);
        core.begin_tick(std::slice::from_ref(&on_the_way));
        assert_eq!(core.route_of(robot), Some(["M".to_owned()].as_slice()));
        assert_eq!(core.releases.get(&robot).map(|r| r.until), Some(0));
    }

    /// A robot that drives by releases and still reports holding still after
    /// its Resume landed is resumed again, once a second, as any robot traffic
    /// let go: it holds still on the fleet's own Pause. See ADR-088 and
    /// ADR-103.
    #[test]
    fn a_robot_driving_by_releases_still_held_after_its_resume_is_resumed_again() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = held_for_want_of_a_route(robot);
        let mut still = handed_over(
            driving(robot, x_of(&route[0]), task),
            ROUTE_WINDOW_CONTRACT,
            &[],
        );
        still.paused = true;
        still.route_next = Some(1);
        still.released_until = Some(0);
        still.reported_executing = Some(task);
        assert!(sent_to(
            &core.begin_tick(std::slice::from_ref(&still)),
            robot,
            &Interrupt::Resume
        ));
        core.finish_tick();
        let mut again = 0;
        for _ in 0..3 {
            core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
            let d = core.begin_tick(std::slice::from_ref(&still));
            core.finish_tick();
            assert!(!sent_to(&d, robot, &Interrupt::Pause));
            again += usize::from(sent_to(&d, robot, &Interrupt::Resume));
        }
        assert!(again >= 2, "resumed again: {again}");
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
    pub(super) fn full_fidelity(robot_id: Uuid, x: f64) -> RobotInput {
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
    pub(super) fn on_boot(mut robot: RobotInput, boot: &str, taken: Option<&str>) -> RobotInput {
        robot.handover.report.boot_id = Some(boot.into());
        robot.handover.report.handover_boot_id = taken.map(Into::into);
        robot.handover.heard_wall_ms = Some(0);
        robot
    }

    /// `robot` having announced `boot`.
    pub(super) fn announcing(mut robot: RobotInput, boot: &str) -> RobotInput {
        robot.handover.announce = Some(probe_fleet_interface::RobotAnnounce {
            robot_id: robot.robot_id,
            boot_id: boot.into(),
            software_version: "1".into(),
            contract_version: 2,
            model: "m".into(),
            capabilities: Vec::new(),
            announced_at_ms: 0,
            drive: None,
            hardware: None,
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

    /// A robot back from a reboot with the failure of its work kept across it
    /// did not lose the work: the work ends by the failure's cause, not as
    /// lost, in the tick the failure comes in.
    #[test]
    fn work_whose_failure_comes_back_with_a_rebooted_robot_ends_by_its_cause() {
        let mut core = core_with_world();
        core.set_claim_window_ms(600_000);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[on_boot(full_fidelity(robot, 0.0), "b1", Some("b1"))]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut rebooted = on_boot(back_without(robot, task, 0.0), "b2", None);
        rebooted.task_events = vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "navigation_failed".into(),
            handshake: None,
            attempt: 0,
        }];
        core.begin_tick(&[rebooted]);
        core.finish_tick();
        let log = format!("{:?}", core.event_log().events());
        assert!(!log.contains(LOST), "not ended as lost");
        assert!(log.contains("navigation_failed"), "ended by its cause");
    }

    /// A robot that booted again and lists the work it took before as finished
    /// finished it: the work completes, nothing is lost.
    #[test]
    fn work_its_robot_booted_since_lists_as_finished_completes() {
        let mut core = core_with_world();
        core.set_claim_window_ms(600_000);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[on_boot(full_fidelity(robot, 0.0), "b1", Some("b1"))]);
        assert_eq!(d1.dispatches[0].task_uuid, task);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut finished = on_boot(back_without(robot, task, 0.0), "b2", None);
        finished.reported_task = None;
        finished.reported_completed = vec![task];
        assert!(
            released_over(&mut core, 3, &[finished]).is_empty(),
            "nothing is lost"
        );
        assert_eq!(core.missions()[0].state(), MissionState::Completed);
    }

    /// A robot back without its work, the work cancelled before the fleet
    /// judges it lost, holds nothing to stop: the robot only ever got the
    /// cancel of a task it was not on, so no ending of it comes. The fleet's
    /// memory of the task is let go, no alarm stands for it, and the robot
    /// takes work again, though it still names the cancelled mission.
    #[test]
    fn cancelled_work_its_robot_came_back_without_is_forgotten() {
        let mut core = core_with_world();
        core.set_claim_window_ms(600_000);
        let (mission, task) = nav_mission_to("M");
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[full_fidelity(robot, 0.0)]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut back = back_without(robot, task, 0.0);
        back.available = false;
        back.reported_mission = Some(mission_uuid);
        assert!(released_over(&mut core, 3, std::slice::from_ref(&back)).is_empty());
        core.cancel_mission(mission_uuid).unwrap();

        assert_eq!(
            released_over(&mut core, 1, std::slice::from_ref(&back)),
            vec![(robot, task)],
            "the memory of the task is let go"
        );
        for _ in 0..=(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS) {
            assert!(!stop_sent(
                &core.begin_tick(std::slice::from_ref(&back)),
                robot,
                task
            ));
            core.finish_tick();
        }
        assert_eq!(task_mismatch(&core, robot), None);

        let mut free = full_fidelity(robot, 0.0);
        free.reported_mission = Some(mission_uuid);
        let (next, _) = nav_mission_to("A");
        core.submit_mission(next).unwrap();
        assert_eq!(
            core.begin_tick(&[free]).dispatches.len(),
            1,
            "it takes work again"
        );
    }

    /// A robot the drive shadow holds paused is handed over paused: the robot
    /// takes the handover whole, and one that names no pause would let the
    /// shadow's pause go and drive on toward the robot it was held for.
    #[test]
    fn a_robot_the_shadow_holds_is_handed_over_paused() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let other = Uuid::new_v4();
        let announced = announcing(on_boot(input(robot, 0.0, 0.0, true), "b1", None), "b1");
        core.shadow_paused.insert(robot, vec![other]);
        let inits = core.plan_handovers(std::slice::from_ref(&announced));
        assert_eq!(inits.len(), 1);
        assert!(inits[0].paused, "the shadow's pause is named");

        let mut core = core_with_world();
        let inits = core.plan_handovers(std::slice::from_ref(&announced));
        assert!(!inits[0].paused, "a robot nothing holds is not");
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
    /// it past the window, and the task is not sent out again: not to it, which
    /// would start the work twice, nor to an idle robot beside it.
    #[test]
    fn restored_work_its_robot_reclaims_survives_the_claim_window() {
        let robot = Uuid::new_v4();
        let (mut core, task) = restored_with_a_bound_mission(robot);
        let mut report = input(robot, 0.0, 0.0, false);
        report.reported_task = Some(task);
        let idle = input(Uuid::new_v4(), 0.0, 0.0, true);

        for _ in 0..7 {
            let decision = core.begin_tick(&[report.clone(), idle.clone()]);
            assert!(
                decision.dispatches.iter().all(|d| d.task_uuid != task),
                "the reclaimed task went out again: {decision:?}"
            );
            core.finish_tick();
        }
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

    /// The robot an order named is the order's own fact, kept whatever the
    /// robot's channel: a conduit robot that has not started the work has
    /// nothing to report it by, so a restart that dropped the name would hand
    /// the work to whichever robot is free.
    #[test]
    fn a_conduit_robot_named_by_an_order_keeps_its_unstarted_work_across_a_restart() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let conduit = |robot, serial, available| {
            let mut i = with_serial(input(robot, 0.0, 0.0, available), serial);
            i.capabilities.add(capability::FULL_FIDELITY_STATE);
            i
        };
        let (named, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut before = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        before.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-PIN-FF",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: Some("AMR-7".to_owned()),
            },
        ));
        let inputs = [conduit(named, "AMR-7", false)];
        before.begin_tick(&inputs);
        before.begin_tick(&inputs);

        let mut core = core_with_world();
        core.restore(through_the_ledger(&before, &inputs));
        let mission = core.missions()[0].id();
        assert_eq!(core.mission_robot.get(&mission), Some(&named));
        assert!(core.named_missions.contains(&mission));

        let decision = core.begin_tick(&[
            conduit(named, "AMR-7", false),
            conduit(other, "AMR-9", true),
        ]);
        assert!(
            decision.dispatches.is_empty(),
            "the work waits for the robot its order named: {:?}",
            decision.dispatches
        );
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

    /// A copy of a failure the fleet already took records nothing again: a
    /// robot carries its last failure in every state frame until its next
    /// dispatch, and the adapter passes it on once more after a reconnect.
    #[test]
    fn a_failure_taken_once_is_not_recorded_again() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let old = handshake_report(TransferPhase::After, PayloadHolder::Robot);
        let (mut core, _host) = fail_handover("pick", Some(&old));
        let (mission, robot, task) = held_pick(&core);
        core.take_events();

        let mut replay = loader(robot, 0.0);
        replay.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "handshake failed".into(),
            handshake: Some(old.clone()),
            attempt: 1,
        });
        core.begin_tick(&[replay]);
        core.finish_tick();
        let again = core
            .take_events()
            .into_iter()
            .filter(|e| matches!(e, ProbeEvent::TaskFailed { .. }))
            .count();
        assert_eq!(again, 0, "recorded once");
        assert!(core.held().contains_key(&mission), "still held");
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

    /// A held robot's frame says what its hold says of the payload, not that it
    /// carries one: the held list and the robot tell one story. It still takes
    /// no other work and no charge.
    #[test]
    fn a_held_robot_is_judged_as_its_hold_judges_the_payload() {
        use probe_fleet_interface::equipment::{HandshakeCause, PayloadHolder, TransferPhase};
        for kind in ["pick", "drop"] {
            let mismatch = HandshakeFailure {
                cause: Some(HandshakeCause::LoadMismatch),
                ..handshake_report(TransferPhase::After, PayloadHolder::Robot)
            };
            let (core, _host) = fail_handover(kind, Some(&mismatch));
            let hold = core.held().values().next().expect("held").clone();
            assert_eq!(hold.judgement, PayloadJudgement::Unknown, "{kind}");
            assert_eq!(
                core.payload_judgements().get(&hold.robot),
                Some(&PayloadJudgement::Unknown),
                "{kind}"
            );
            assert!(core.carrying_robots().contains(&hold.robot), "{kind}");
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

    /// A cancel out to send a drive round or make it give way, answered after
    /// the drive's order put it on hold, is spent with that try: once a person
    /// sends the held mission on, the same task goes out again with no cancel
    /// out on it. Left over, it would keep the robot from being sent round or
    /// given way again, and read the robot's own stop of the task as an answer.
    #[test]
    fn a_cancel_answered_after_its_drive_was_held_does_not_outlive_the_hold() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            }],
        );
        core.reroute_cancels.insert(delivery, BTreeSet::new());
        core.take_backs.insert(delivery, carrier);
        core.switched_off_cancels.insert(delivery);
        host.cancel("MES-H");
        report(&mut core, carrier, Vec::new());
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: probe_fleet_interface::CANCELLED.into(),
                handshake: None,
                attempt: 0,
            }],
        );
        let mission = core.held().keys().next().expect("held").as_uuid();
        assert_eq!(core.redirect_held(mission, "A", None), Ok(carrier));
        assert!(
            !core.cancel_out(delivery),
            "no cancel out on the task sent on: reroute {} take back {} switched off {}",
            core.reroute_cancels.contains_key(&delivery),
            core.take_backs.contains_key(&delivery),
            core.switched_off_cancels.contains(&delivery)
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
    pub(super) fn handed_over(robot: RobotInput, contract: u32, fitted: &[&str]) -> RobotInput {
        let mut robot = announcing(on_boot(robot, "b1", Some("b1")), "b1");
        let announce = robot.handover.announce.as_mut().expect("announced");
        announce.contract_version = contract;
        announce.capabilities = fitted.iter().map(|c| (*c).to_owned()).collect();
        robot
    }

    pub(super) fn standing<'a>(
        core: &'a FleetCore,
        alarm_code: &str,
        robot: Uuid,
    ) -> Option<&'a Alarm> {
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

    /// A robot's missing fitted capability stays alarmed through a world swap:
    /// the swap changes the layout, not what the robot announces.
    #[test]
    fn a_missing_capability_alarm_stands_through_a_world_swap() {
        use probe_fleet_interface::CONTRACT_VERSION;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let unfitted = || {
            handed_over(
                rf_loader(robot, 0.0),
                CONTRACT_VERSION,
                &[capability::LOAD_HANDLING],
            )
        };
        core.begin_tick(&[unfitted()]);
        core.finish_tick();
        assert!(standing(&core, CAPABILITY_MISSING_CODE, robot).is_some());
        let (graph, zones) = line_world();
        core.reserve_world(parts_of(graph, zones));
        for tick in 0..4 {
            core.begin_tick(&[unfitted()]);
            core.finish_tick();
            assert!(
                standing(&core, CAPABILITY_MISSING_CODE, robot).is_some(),
                "tick {tick} after the reservation"
            );
        }
        assert!(!core.world_reserved(), "swapped");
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

    /// A line A – M – B – C with a way round B by P: switched off, B → C
    /// leaves the way A – M – P – C.
    fn detour_core() -> FleetCore {
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("M", 10.0, 0.0),
                node("B", 20.0, 0.0),
                node("C", 30.0, 0.0),
                node("P", 20.0, 10.0),
            ],
            &[
                two_way("AM", "A", "M"),
                two_way("MB", "M", "B"),
                two_way("BC", "B", "C"),
                two_way("MP", "M", "P"),
                two_way("PC", "P", "C"),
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

    /// Dispatches `robot`, as `at` says it stands at A, to C on
    /// [`detour_core`]'s straight way; its task.
    fn driving_to_c(core: &mut FleetCore, robot: Uuid, at: &RobotInput) -> Uuid {
        let (mission, task) = nav_mission_to("C");
        core.submit_mission(mission).unwrap();
        let decision = core.begin_tick(std::slice::from_ref(at));
        assert!(decision.dispatches.iter().any(|d| d.task_uuid == task));
        core.confirm_dispatch(task, robot);
        core.finish_tick();
        assert_eq!(core.routes[&robot], ["A", "M", "B", "C"]);
        task
    }

    fn cancels(decision: &TickDecision, robot: Uuid) -> bool {
        decision
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::CancelTask { .. }))
    }

    /// A link switched off ahead of a robot far enough off to stop short of it
    /// cancels its work, which goes out again on a way round the link: the
    /// cancel is no failure.
    #[test]
    fn a_link_switched_off_ahead_sends_the_work_round_it() {
        let mut core = detour_core();
        let robot = Uuid::new_v4();
        let task = driving_to_c(&mut core, robot, &input(robot, 0.0, 0.0, true));
        core.set_overrides(Overrides::from_wire([("link", "BC", false)]));

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
        core.finish_tick();
        core.take_events();

        let mut answer = input(robot, 0.0, 0.0, true);
        answer.task_events = vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.into(),
            handshake: None,
            attempt: 0,
        }];
        let mut again = None;
        for tick in [answer, input(robot, 0.0, 0.0, true)] {
            let decision = core.begin_tick(std::slice::from_ref(&tick));
            again = again.or_else(|| {
                decision
                    .dispatches
                    .iter()
                    .find(|d| d.task_uuid == task)
                    .map(|d| d.spec.route.clone())
            });
            core.finish_tick();
        }
        let route = again.expect("the work goes out again");
        assert!(route.contains(&"P".to_owned()), "{route:?}");
        assert!(
            !core
                .take_events()
                .iter()
                .any(|e| matches!(e, ProbeEvent::TaskFailed { .. })),
            "a cancel to keep off a switched-off link is no failure"
        );
    }

    /// A robot too near a switched-off link's start to stop short of it drives
    /// on: nothing is cancelled, and its passing is noted once.
    #[test]
    fn a_robot_too_near_a_switched_off_link_drives_on_and_it_is_noted_once() {
        let mut core = detour_core();
        let robot = Uuid::new_v4();
        let task = driving_to_c(&mut core, robot, &input(robot, 0.0, 0.0, true));
        core.take_events();
        // Heading for B, 0.3 m short of it at 1 m/s.
        let near = RobotInput {
            route_next: Some(2),
            reported_executing: Some(task),
            drive: crate::drive_shadow::DriveNow {
                speed: 1.0,
                decel: Some(0.5),
                ..crate::drive_shadow::DriveNow::default()
            },
            ..input(robot, 19.7, 0.0, false)
        };
        core.set_overrides(Overrides::from_wire([("link", "BC", false)]));
        for _ in 0..2 {
            let decision = core.begin_tick(std::slice::from_ref(&near));
            assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
            core.finish_tick();
        }
        let noted = core
            .take_events()
            .iter()
            .filter(|e| {
                matches!(e, ProbeEvent::AlarmRaised { alarm_code, standing: false, .. }
                    if alarm_code == SWITCHED_OFF_PASSED_CODE)
            })
            .count();
        assert_eq!(noted, 1);

        // Standing still at B, it has not set off on B → C: it is turned.
        let standing = RobotInput {
            route_next: Some(3),
            ..input(robot, 20.0, 0.0, false)
        };
        let decision = core.begin_tick(std::slice::from_ref(&standing));
        assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
    }

    /// A robot not yet let drive onto a switched-off link is let drive no
    /// further than the node before it, and its work is cancelled once it
    /// stands at the end of what it holds.
    #[test]
    fn a_robot_not_let_onto_a_switched_off_link_is_turned_where_its_release_ends() {
        let mut core = detour_core();
        let robot = Uuid::new_v4();
        let start = handed_over(input(robot, 0.0, 0.0, true), ROUTE_WINDOW_CONTRACT, &[]);
        let task = driving_to_c(&mut core, robot, &start);
        core.releases.get_mut(&robot).expect("released").until = 1;
        core.set_overrides(Overrides::from_wire([("link", "BC", false)]));

        let at = |x: f64, next: usize| RobotInput {
            route_next: Some(next),
            reported_executing: Some(task),
            ..handed_over(input(robot, x, 0.0, false), ROUTE_WINDOW_CONTRACT, &[])
        };
        let decision = core.begin_tick(&[at(0.0, 1)]);
        assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
        assert!(
            decision.interrupts.iter().all(|i| !matches!(
                i.interrupt,
                Interrupt::Release { released_until, .. } if released_until > 2
            )),
            "never onto B → C: {:?}",
            decision.interrupts
        );
        assert!(core.releases[&robot].until <= 2);
        core.finish_tick();

        core.releases.get_mut(&robot).expect("released").until = 2;
        let decision = core.begin_tick(&[at(20.0, 3)]);
        assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
    }

    /// A robot let drive no further than the node before a switched-off link
    /// brakes to stop there: within its stopping way of that node it is not
    /// taken to drive on over the link, so its passing is not noted, and its
    /// work is cancelled once it stands there.
    #[test]
    fn a_robot_braking_to_where_its_release_ends_is_not_noted_passing_a_switched_off_link() {
        let mut core = detour_core();
        let robot = Uuid::new_v4();
        let start = handed_over(input(robot, 0.0, 0.0, true), ROUTE_WINDOW_CONTRACT, &[]);
        let task = driving_to_c(&mut core, robot, &start);
        core.releases.get_mut(&robot).expect("released").until = 2;
        core.set_overrides(Overrides::from_wire([("link", "BC", false)]));
        core.take_events();

        // Heading for B, 0.5 m short of it at 0.7 m/s: inside its stopping way.
        let braking = RobotInput {
            route_next: Some(2),
            reported_executing: Some(task),
            drive: crate::drive_shadow::DriveNow {
                speed: 0.7,
                decel: Some(0.5),
                ..crate::drive_shadow::DriveNow::default()
            },
            ..handed_over(input(robot, 19.5, 0.0, false), ROUTE_WINDOW_CONTRACT, &[])
        };
        let decision = core.begin_tick(std::slice::from_ref(&braking));
        assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
        core.finish_tick();
        assert!(
            !core.take_events().iter().any(|e| matches!(
                e,
                ProbeEvent::AlarmRaised { alarm_code, .. } if alarm_code == SWITCHED_OFF_PASSED_CODE
            )),
            "it stops at B and never drives onto B → C"
        );

        let standing = RobotInput {
            route_next: Some(3),
            reported_executing: Some(task),
            ..handed_over(input(robot, 20.0, 0.0, false), ROUTE_WINDOW_CONTRACT, &[])
        };
        let decision = core.begin_tick(std::slice::from_ref(&standing));
        assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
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
    pub(super) fn stall_core() -> (FleetCore, Uuid) {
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
    pub(super) fn stall_ticks(core: &mut FleetCore, inputs: &[RobotInput], n: usize) {
        for _ in 0..n {
            core.clock.tick().expect("a tick");
            core.traffic(inputs);
        }
    }

    /// Ticks in the one-second limit of [`stall_core`].
    pub(super) fn ticks_in_limit() -> usize {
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
            params: std::collections::BTreeMap::new(),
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

    /// Held for a zone no one stands in but another robot was let into, a
    /// robot's stall alarm names that robot, so a deadlock's waits can be
    /// followed through it.
    #[test]
    fn a_robot_held_for_a_zone_another_was_let_into_names_that_robot() {
        let (mut core, robot) = stall_core();
        let let_in = Uuid::new_v4();
        core.take_route(
            let_in,
            Uuid::new_v4(),
            vec!["A".into(), "B".into()],
            (0.0, 0.0),
        );
        // First asked, first let in; neither moves.
        let inputs = [
            with_serial(input(let_in, 3.0, 0.0, false), "AMR-2"),
            input(robot, 3.0, 0.0, false),
        ];
        stall_ticks(&mut core, &inputs, ticks_in_limit() + 1);
        assert!(core.paused.contains(&robot), "traffic holds it");
        assert!(!core.paused.contains(&let_in), "the other was let in");
        let alarm = core
            .active_alarms()
            .find(|a| a.code.as_str() == DRIVE_STALLED_CODE && a.source == robot.to_string())
            .expect("the alarm");
        assert_eq!(
            alarm.params.get("variant").map(String::as_str),
            Some("traffic_reserved")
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

    /// A door's protocol: its middle stage drives through the door.
    fn door_protocol(id: &str, medium: &str) -> PinnedProtocol {
        let stage = |name: &str, action| probe_world::protocol::Stage {
            name: name.to_owned(),
            expect: Vec::new(),
            expect_off: Vec::new(),
            output: Vec::new(),
            timeout_s: 30,
            action,
        };
        let body = probe_world::ProtocolBody {
            stages: vec![
                stage("open", None),
                stage("pass", Some(probe_world::protocol::StageAction::Pass)),
                stage("close", None),
            ],
            ..probe_world::ProtocolBody::default()
        };
        PinnedProtocol::new(id.to_owned(), 2, medium.to_owned(), false, body)
    }

    /// The port of door `DOOR-1` on `node`, running protocol `door`.
    fn door_port(id: &str, node: &str) -> probe_world::Port {
        let mut port = labelled_port(id, id);
        port.node_id = node.to_owned();
        port.equip_id = Some("DOOR-1".to_owned());
        port.comm_id = Some(format!("RF-{id}"));
        port.direct_comm = Some(probe_world::DirectComm {
            protocol_id: "door".to_owned(),
            timeout_overrides: std::collections::BTreeMap::from([(1, 90)]),
            executor: ProtocolExecutor::Robot,
            retries: 1,
            pause_limit_s: None,
        });
        port
    }

    /// A to B straight through door `DOOR-1` (D1 → D2, 22 m), or round it by C
    /// (about 31 m).
    fn door_graph() -> RouteGraph {
        RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("D1", 10.0, 0.0),
                node("D2", 12.0, 0.0),
                node("B", 22.0, 0.0),
                node("C", 11.0, 10.0),
            ],
            &[
                two_way("AD", "A", "D1"),
                two_way("DOOR", "D1", "D2"),
                two_way("DB", "D2", "B"),
                two_way("AC", "A", "C"),
                two_way("CB", "C", "B"),
            ]
            .concat(),
        )
    }

    pub(super) fn door_world(medium: &str) -> WorldContext {
        WorldContext::with_ports(
            door_graph(),
            vec![],
            &[door_port("P-D1", "D1"), door_port("P-D2", "D2")],
        )
        .with_protocols(vec![door_protocol("door", medium)])
    }

    fn reach(door_pios: &[&'static str]) -> Reach {
        Reach {
            door_pios: door_pios.to_vec(),
            ..Reach::any()
        }
    }

    fn route_nodes(world: &WorldContext, reach: &Reach) -> Vec<String> {
        world.route_for("A", "B", reach).unwrap().node_ids
    }

    /// A route through a door carries it as the robot runs it: entered from
    /// the side it comes from, with that side's port, protocol, stage timeouts,
    /// radio address and retries. See ADR-102.
    #[test]
    fn a_route_through_a_door_carries_the_door_from_the_side_it_enters() {
        let world = door_world("RF");
        let ids = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let passes = world.door_passes(&ids(&["A", "D1", "D2", "B"]));
        assert_eq!(passes.len(), 1, "{passes:?}");
        let pass = &passes[0];
        assert_eq!(pass.equipment_id, "DOOR-1");
        assert_eq!(pass.port, "P-D1");
        assert_eq!((pass.before.as_str(), pass.after.as_str()), ("D1", "D2"));
        assert_eq!(pass.comm_id.as_deref(), Some("RF-P-D1"));
        assert_eq!(pass.retries, 1);
        assert_eq!(
            pass.protocol.body.stages[1].timeout_s, 90,
            "the port's timeout"
        );

        let back = world.door_passes(&ids(&["B", "D2", "D1", "A"]));
        assert_eq!(back[0].port, "P-D2");
        assert_eq!(
            (back[0].before.as_str(), back[0].after.as_str()),
            ("D2", "D1")
        );

        assert!(world.door_passes(&ids(&["A", "C", "B"])).is_empty());
        assert!(
            world.door_passes(&ids(&["A", "D1", "A"])).is_empty(),
            "turning back at a door is no pass"
        );
    }

    /// A robot passes a door only over the PIO module its protocol speaks:
    /// any other is routed round it, as is every robot when the door cannot be
    /// worked.
    #[test]
    fn a_door_is_closed_to_a_robot_that_cannot_pass_it() {
        let through = vec!["A", "D1", "D2", "B"];
        let round = vec!["A", "C", "B"];
        let world = door_world("RF");
        assert_eq!(route_nodes(&world, &reach(&[capability::PIO_RF])), through);
        assert_eq!(route_nodes(&world, &reach(&[])), round, "reads no doors");
        assert_eq!(
            route_nodes(&world, &reach(&[capability::PIO_IR])),
            round,
            "an IR module"
        );
        assert_eq!(
            route_nodes(&door_world("IR"), &reach(&[capability::PIO_IR])),
            through
        );

        let mut off = door_world("RF");
        off.set_overrides(Overrides::from_wire([("port", "P-D2", false)]));
        assert_eq!(
            route_nodes(&off, &Reach::any()),
            round,
            "a door that cannot be worked"
        );
    }

    /// The dispatch of a drive through a door carries the door beside its route.
    #[test]
    fn a_drive_through_a_door_goes_out_with_the_door() {
        let graph = door_graph();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let mut robot = input(Uuid::new_v4(), 0.0, 0.0, true);
        robot.capabilities.add(capability::PIO_RF);
        let mut robot = announcing(robot, "b1");
        robot.handover.announce.as_mut().unwrap().contract_version = DOORS_CONTRACT;

        let tick = core.begin_tick(&[robot]);
        let dispatch = tick
            .dispatches
            .iter()
            .find(|d| d.task_uuid == task)
            .expect("the drive goes out");
        assert_eq!(dispatch.spec.route, vec!["A", "D1", "D2", "B"]);
        assert_eq!(dispatch.spec.doors.len(), 1, "{:?}", dispatch.spec.doors);
        assert_eq!(dispatch.spec.doors[0].before, "D1");
    }

    /// A door is one traffic zone from one side to the other: a robot standing
    /// at a side, or short of it by its arrival radius, holds it, and a robot
    /// coming from the other side is held out until it is free. See ADR-102.
    #[test]
    fn a_door_is_worked_by_one_robot_at_a_time() {
        let world = door_world("RF");
        let door = "door:DOOR-1";
        for (x, y) in [(10.0, 0.0), (9.8, 0.0), (11.0, 0.0), (12.2, 0.0)] {
            assert!(world.zones_of(x, y).contains(&door), "({x}, {y})");
        }
        for (x, y) in [(8.0, 0.0), (11.0, 1.0), (14.0, 0.0)] {
            assert!(!world.zones_of(x, y).contains(&door), "({x}, {y})");
        }

        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(door_graph())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let (holder, robot) = (Uuid::new_v4(), Uuid::new_v4());
        core.routes.insert(
            robot,
            vec!["B".into(), "D2".into(), "D1".into(), "A".into()],
        );
        let verdicts = core.gate_traffic(&[
            input(holder, 9.8, 0.0, false),
            input(robot, 14.0, 0.0, false),
        ]);
        assert!(
            verdicts
                .iter()
                .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause)),
            "the robot on the far side waits for the door: {verdicts:?}"
        );
    }

    /// A door a robot left open stands as the door's alarm, once however many
    /// ticks repeat the report, through the end of the task that left it; the
    /// next task through the door that ends without such a report clears it.
    #[test]
    fn a_door_left_open_stands_against_the_door_until_a_robot_closes_it() {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(door_graph())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let robot_id = Uuid::new_v4();
        let door_robot = |x: f64| {
            let mut robot = input(robot_id, x, 0.0, true);
            robot.capabilities.add(capability::PIO_RF);
            let mut robot = announcing(robot, "b1");
            robot.handover.announce.as_mut().unwrap().contract_version = DOORS_CONTRACT;
            robot
        };
        let standing = |core: &FleetCore| {
            core.active_alarms()
                .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == "DOOR-1")
                .count()
        };
        let drive = |core: &mut FleetCore, to: &str, x: f64| {
            let (mission, task) = nav_mission_to(to);
            core.submit_mission(mission).unwrap();
            let tick = core.begin_tick(&[door_robot(x)]);
            assert!(
                tick.dispatches
                    .iter()
                    .any(|d| d.task_uuid == task && !d.spec.doors.is_empty())
            );
            core.confirm_dispatch(task, robot_id);
            core.finish_tick();
            task
        };

        let first = drive(&mut core, "B", 0.0);
        let mut past = door_robot(14.0);
        past.doors_left_open = vec![probe_fleet_interface::DoorLeftOpen {
            task_id: first,
            equipment_id: "DOOR-1".to_owned(),
            stage: 5,
        }];
        for _ in 0..2 {
            core.begin_tick(std::slice::from_ref(&past));
            core.finish_tick();
        }
        assert_eq!(standing(&core), 1);
        let raised = core
            .event_log()
            .events()
            .iter()
            .filter(|e| {
                matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. }
                    if alarm_code == DOOR_LEFT_OPEN_CODE)
            })
            .count();
        assert_eq!(raised, 1, "a repeated report is taken once");

        let mut arrived = door_robot(22.0);
        arrived.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id,
            task_id: first,
        });
        core.begin_tick(&[arrived]);
        core.finish_tick();
        assert_eq!(
            standing(&core),
            1,
            "the robot that left it open closed nothing"
        );

        let second = drive(&mut core, "A", 22.0);
        let mut back = door_robot(0.0);
        back.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id,
            task_id: second,
        });
        core.begin_tick(&[back]);
        core.finish_tick();
        assert_eq!(standing(&core), 0, "the next robot through closed it");
        assert!(cleared(&core, DOOR_LEFT_OPEN_CODE));
    }

    /// A person who saw the door closed clears its alarm; with nothing standing
    /// there is nothing to confirm, and the next robot that leaves it open
    /// raises it again.
    #[test]
    fn a_person_who_saw_a_door_closed_clears_its_alarm() {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(door_graph())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let robot_id = Uuid::new_v4();
        let standing = |core: &FleetCore| {
            core.active_alarms()
                .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == "DOOR-1")
                .count()
        };
        let leave_open = |core: &mut FleetCore| {
            let mut robot = input(robot_id, 14.0, 0.0, true);
            robot.doors_left_open = vec![probe_fleet_interface::DoorLeftOpen {
                task_id: Uuid::new_v4(),
                equipment_id: "DOOR-1".to_owned(),
                stage: 5,
            }];
            core.begin_tick(&[robot]);
            core.finish_tick();
        };

        assert_eq!(core.confirm_door_closed("DOOR-1"), Err(DoorNotLeftOpen));
        leave_open(&mut core);
        assert_eq!(standing(&core), 1);
        assert_eq!(core.confirm_door_closed("DOOR-1"), Ok(()));
        assert_eq!(standing(&core), 0);
        assert!(cleared(&core, DOOR_LEFT_OPEN_CODE));
        assert_eq!(core.confirm_door_closed("DOOR-1"), Err(DoorNotLeftOpen));
        leave_open(&mut core);
        assert_eq!(standing(&core), 1, "left open again, it stands again");
    }

    /// A door left open stays so across a restart: its alarm stands again in
    /// the new process, the robot's repeated report of it is not taken twice,
    /// and a person who sees it closed clears it there.
    #[test]
    fn a_door_left_open_stays_left_open_across_a_restart() {
        let fresh = || {
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(door_graph())),
                Box::new(BasicTrafficManager::new()),
            );
            core.install_world(door_world("RF"));
            core
        };
        let standing = |core: &FleetCore| {
            core.active_alarms()
                .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == "DOOR-1")
                .count()
        };
        let robot_id = Uuid::new_v4();
        let mut robot = input(robot_id, 14.0, 0.0, true);
        robot.doors_left_open = vec![probe_fleet_interface::DoorLeftOpen {
            task_id: Uuid::new_v4(),
            equipment_id: "DOOR-1".to_owned(),
            stage: 5,
        }];
        let mut before = fresh();
        before.begin_tick(std::slice::from_ref(&robot));
        before.finish_tick();
        assert_eq!(standing(&before), 1);

        let mut core = fresh();
        core.restore(through_the_ledger(&before, &[]));
        assert_eq!(standing(&core), 1, "it stands again");
        core.begin_tick(std::slice::from_ref(&robot));
        core.finish_tick();
        let raised = core
            .event_log()
            .events()
            .iter()
            .filter(|e| {
                matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. }
                    if alarm_code == DOOR_LEFT_OPEN_CODE)
            })
            .count();
        assert_eq!(raised, 1, "the repeated report is taken once");
        assert_eq!(core.confirm_door_closed("DOOR-1"), Ok(()));
        assert_eq!(standing(&core), 0);
    }

    /// A door's zone carries its outline for the console, which has no overlay
    /// zone to draw it from; the site's own zones do not.
    #[test]
    fn a_door_zone_carries_its_outline() {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(door_graph())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let states = core.zone_states(&[(Uuid::new_v4(), 11.0, 0.0)]);
        let door = states
            .iter()
            .find(|s| s.zone_id == "door:DOOR-1")
            .expect("the robot holds the door");
        let outline = door.polygon.as_ref().expect("an outline");
        assert_eq!(outline.len(), 4);
        assert!(
            states
                .iter()
                .filter(|s| !s.zone_id.starts_with("door:"))
                .all(|s| s.polygon.is_none())
        );
    }

    /// A core on `graph` carrying door `DOOR-1`, with one navigate mission to B
    /// sent to a robot that passes the door; the robot and the task.
    fn door_core_sent_to_b(graph: RouteGraph) -> (FleetCore, RobotInput, Uuid) {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(
            WorldContext::with_ports(
                graph,
                vec![],
                &[door_port("P-D1", "D1"), door_port("P-D2", "D2")],
            )
            .with_protocols(vec![door_protocol("door", "RF")]),
        );
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let mut robot = input(Uuid::new_v4(), 0.0, 0.0, true);
        robot.capabilities.add(capability::PIO_RF);
        let mut robot = announcing(robot, "b1");
        robot.handover.announce.as_mut().unwrap().contract_version = DOORS_CONTRACT;
        let tick = core.begin_tick(std::slice::from_ref(&robot));
        assert!(tick.dispatches.iter().any(|d| d.task_uuid == task));
        core.confirm_dispatch(task, robot.robot_id);
        core.finish_tick();
        (core, robot, task)
    }

    /// The robot, standing at `x`, reports its task failed at the door, `place`.
    fn failed_at_the_door(
        robot: &RobotInput,
        task: Uuid,
        x: f64,
        place: probe_fleet_interface::DoorPlace,
    ) -> RobotInput {
        let mut robot = robot.clone();
        robot.position = (x, 0.0);
        robot.task_events.push(RobotTaskEvent::TaskFailed {
            robot_id: robot.robot_id,
            task_id: task,
            error: "door".to_owned(),
            handshake: None,
            door: Some(Box::new(probe_fleet_interface::DoorFailure {
                equipment_id: "DOOR-1".to_owned(),
                stage: 2,
                place,
                cause: Some(HandshakeCause::NoSignal),
                retries_used: 0,
            })),
            attempt: 0,
        });
        robot
    }

    /// A robot that could not open a door in front of it is sent on round the
    /// door when there is a way: the task goes out again, not failed, on a route
    /// that keeps off the door. See ADR-102.
    #[test]
    fn a_task_failed_in_front_of_a_door_goes_out_again_round_it() {
        use probe_fleet_interface::DoorPlace::Before;
        let (mut core, robot, task) = door_core_sent_to_b(door_graph());
        core.begin_tick(&[failed_at_the_door(&robot, task, 10.0, Before)]);
        core.finish_tick();
        assert_eq!(core.missions()[0].state(), MissionState::Running);

        let mut standing = robot.clone();
        standing.position = (10.0, 0.0);
        let tick = core.begin_tick(&[standing]);
        let again = tick
            .dispatches
            .iter()
            .find(|d| d.task_uuid == task)
            .expect("the task goes out again");
        assert_eq!(again.spec.route, vec!["D1", "A", "C", "B"]);
        assert!(again.spec.doors.is_empty(), "{:?}", again.spec.doors);
    }

    /// With no way round the door, or after a failure in the door, the task
    /// fails as any failure does.
    #[test]
    fn a_task_failed_at_a_door_with_no_way_round_fails() {
        use probe_fleet_interface::DoorPlace::{Before, Inside};
        let straight = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("D1", 10.0, 0.0),
                node("D2", 12.0, 0.0),
                node("B", 22.0, 0.0),
            ],
            &[
                two_way("AD", "A", "D1"),
                two_way("DOOR", "D1", "D2"),
                two_way("DB", "D2", "B"),
            ]
            .concat(),
        );
        for (graph, place, x) in [(straight, Before, 10.0), (door_graph(), Inside, 11.0)] {
            let (mut core, robot, task) = door_core_sent_to_b(graph);
            core.begin_tick(&[failed_at_the_door(&robot, task, x, place)]);
            core.finish_tick();
            assert_eq!(
                core.missions()[0].state(),
                MissionState::Failed,
                "{place:?}"
            );
        }
    }

    /// A robot told to stop work at a door clears the door before it says it
    /// is done: while its report still names the stopped task it is given no new
    /// work and no person is called, and once it reports the cancel it is.
    /// See ADR-102.
    #[test]
    fn a_robot_clearing_a_door_after_a_cancel_takes_no_work_until_it_is_done() {
        let (mut core, robot, task) = door_core_sent_to_b(door_graph());
        let mission = core.missions()[0].id().as_uuid();
        core.cancel_mission(mission).unwrap();
        let (next, next_task) = nav_mission_to("A");
        core.submit_mission(next).unwrap();

        let mut clearing = robot.clone();
        clearing.position = (11.0, 0.0);
        clearing.reported_executing = Some(task);
        clearing.reported_task = None;
        for _ in 0..3 {
            let tick = core.begin_tick(std::slice::from_ref(&clearing));
            assert!(
                tick.dispatches.iter().all(|d| d.task_uuid != next_task),
                "no new work while it clears the door"
            );
            core.finish_tick();
        }
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == TASK_MISMATCH_CODE),
            "clearing a door is no mismatch"
        );

        let mut done = robot.clone();
        done.position = (12.0, 0.0);
        done.task_events.push(RobotTaskEvent::TaskFailed {
            robot_id: robot.robot_id,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            door: None,
            attempt: 0,
        });
        core.begin_tick(&[done]);
        core.finish_tick();
        let mut idle = robot.clone();
        idle.position = (12.0, 0.0);
        let tick = core.begin_tick(&[idle]);
        assert!(
            tick.dispatches.iter().any(|d| d.task_uuid == next_task),
            "the next work goes out once it is done"
        );
    }

    // ── A robot that drives by releases (ADR-103) ──

    /// A straight line of `n` nodes one metre apart, `N0` at the origin, each
    /// link at `speed` m/s.
    pub(super) fn line_graph(n: u32, speed: Option<f64>) -> RouteGraph {
        let nodes = (0..n)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        let links: Vec<RouteLink> = (1..n)
            .map(|i| RouteLink {
                speed_limit: speed,
                ..link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}"))
            })
            .collect();
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    fn line_route(n: u32) -> Vec<String> {
        (0..n).map(|i| format!("N{i}")).collect()
    }

    pub(super) fn core_on_line(graph: &RouteGraph, zones: Vec<Zone>) -> FleetCore {
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph.clone(), zones)
    }

    /// `robot` at `x` on the line, driving `task` by releases toward the route
    /// node at `next`.
    fn releasing(robot: Uuid, x: f64, next: usize, task: Uuid) -> RobotInput {
        let mut robot = handed_over(input(robot, x, 0.0, false), ROUTE_WINDOW_CONTRACT, &[]);
        robot.route_next = Some(next);
        robot.reported_executing = Some(task);
        robot
    }

    /// Gives `robot` the line route for `task`, released up to `until`.
    fn hold_release(
        core: &mut FleetCore,
        robot: Uuid,
        task: Uuid,
        route: Vec<String>,
        until: usize,
    ) {
        core.take_route(robot, task, route, (0.0, 0.0));
        core.releases.insert(
            robot,
            RouteRelease {
                task,
                attempt: 1,
                until,
                revision: 0,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
            },
        );
    }

    /// The releases sent to `robot`, as (number, index).
    fn released(verdicts: &[InterruptIntent], robot: Uuid) -> Vec<(u32, u32)> {
        verdicts
            .iter()
            .filter(|v| v.robot_id == robot)
            .filter_map(|v| match v.interrupt {
                Interrupt::Release {
                    revision,
                    released_until,
                    ..
                } => Some((revision, released_until)),
                _ => None,
            })
            .collect()
    }

    fn holds_still(verdicts: &[InterruptIntent], robot: Uuid) -> bool {
        verdicts.iter().any(|v| {
            v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause | Interrupt::Resume)
        })
    }

    /// A robot that drives by releases is let go up to the node short of a
    /// zone another robot holds, and on through it once the zone is free, each
    /// release with the next number, never paused. Released into the zone, it
    /// holds it: another robot asking for it is held out.
    #[test]
    fn a_release_stops_short_of_a_held_zone_and_grows_once_it_is_free() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, vec![square_zone("Z", 6.5, 7.5)]);
        let (robot, holder, other, task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, robot, task, line_route(10), 1);
        let at = releasing(robot, 0.5, 1, task);

        let verdicts = core.gate_traffic(&[at.clone(), input(holder, 7.0, 0.0, false)]);
        assert_eq!(
            released(&verdicts, robot),
            [(1, 6)],
            "short of the held zone"
        );
        assert!(!holds_still(&verdicts, robot), "traffic does not pause it");

        let verdicts = core.gate_traffic(std::slice::from_ref(&at));
        assert_eq!(
            released(&verdicts, robot),
            [(2, 8)],
            "once free, through it to the node past it"
        );

        let verdicts = core.gate_traffic(std::slice::from_ref(&at));
        assert!(
            released(&verdicts, robot).is_empty(),
            "nothing more to let go"
        );

        core.routes
            .insert(other, (5..10).map(|i| format!("N{i}")).collect());
        let verdicts = core.gate_traffic(&[at, input(other, 5.0, 0.0, false)]);
        assert!(
            verdicts
                .iter()
                .any(|v| v.robot_id == other && matches!(v.interrupt, Interrupt::Pause)),
            "the zone released into is the robot's: {verdicts:?}"
        );
    }

    /// A robot on a contract older than releases is paused as before and sent
    /// none.
    #[test]
    fn a_robot_on_an_older_contract_is_paused_as_before() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, vec![square_zone("Z", 6.5, 7.5)]);
        let (robot, holder, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        core.take_route(robot, task, line_route(10), (0.0, 0.0));
        let mut older = handed_over(input(robot, 5.5, 0.0, false), DOORS_CONTRACT, &[]);
        older.route_next = Some(6);
        older.reported_executing = Some(task);

        let verdicts = core.gate_traffic(&[older, input(holder, 7.0, 0.0, false)]);
        assert!(
            verdicts
                .iter()
                .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause)),
            "{verdicts:?}"
        );
        assert!(released(&verdicts, robot).is_empty());
    }

    /// With nothing in the way a robot is let go three nodes on at the least,
    /// and further where the links are fast enough to need more way to stop.
    #[test]
    fn a_release_window_is_three_nodes_at_the_least() {
        let slow = line_graph(10, Some(0.5));
        let mut core = core_on_line(&slow, Vec::new());
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 1);
        let verdicts = core.gate_traffic(&[releasing(robot, 0.5, 1, task)]);
        assert_eq!(released(&verdicts, robot), [(1, 3)], "three nodes from N1");

        let fast = line_graph(10, None);
        let core = core_on_line(&fast, Vec::new());
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.release_window(&line_route(10), 1),
            7,
            "the way to stop from 2 m/s, a release arriving late"
        );
    }

    /// Of two links between the same nodes the first as authored gives the
    /// pair its top speed, limited or not, and nodes no link joins are taken
    /// at the unlimited speed.
    #[test]
    fn a_link_pair_drives_at_its_first_links_speed() {
        let nodes = (0..4)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        let at = |id: &str, from: &str, to: &str, speed| RouteLink {
            speed_limit: speed,
            ..link(id, from, to)
        };
        let links = [
            at("slow-first", "N0", "N1", Some(0.5)),
            at("fast-second", "N0", "N1", Some(1.5)),
            at("free-first", "N1", "N2", None),
            at("slow-second", "N1", "N2", Some(0.5)),
            at("back", "N1", "N0", Some(0.7)),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let core = core_on_line(&graph, Vec::new());
        let world = core.world.as_ref().expect("a world");
        let speeds = [
            ("N0", "N1", 0.5),
            ("N1", "N2", UNLIMITED_LINK_SPEED_MPS),
            ("N1", "N0", 0.7),
            ("N2", "N3", UNLIMITED_LINK_SPEED_MPS),
            ("N2", "N1", UNLIMITED_LINK_SPEED_MPS),
            ("N9", "N0", UNLIMITED_LINK_SPEED_MPS),
        ];
        for (from, to, speed) in speeds {
            assert!(
                (world.link_speed(from, to) - speed).abs() < f64::EPSILON,
                "{from} to {to}: {}",
                world.link_speed(from, to)
            );
        }
    }

    /// Whether the graph holds every node of a robot's route is judged as the
    /// route is stored, new or in place of another, and again when the live
    /// layer switches one of its nodes off or on and when the world is
    /// replaced or exchanged for a reserved one; it goes with the route.
    /// Traffic asks for the zone ahead of a route the graph knows and for none
    /// ahead of one it does not, as a pass over the route's nodes has it.
    #[test]
    fn whether_the_graph_knows_a_route_is_judged_at_each_way_in() {
        let graph = line_graph(10, None);
        let zones = vec![square_zone("Z", 6.5, 7.5)];
        let mut core = core_on_line(&graph, zones.clone());
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        let at = releasing(robot, 0.5, 1, task);
        let judged = |core: &FleetCore| {
            assert_eq!(routes_judged(core), 1);
            core.route_known[&robot]
        };
        let asked = |core: &FleetCore| {
            let progress = HashMap::from([(robot, RouteProgress::Next(1))]);
            let (_, turns, _) = core
                .traffic_requests(std::slice::from_ref(&at), &progress)
                .expect("a world");
            match turns.as_slice() {
                [TrafficTurn::Release(step)] => step.first.clone(),
                _ => panic!("one release step"),
            }
        };
        let ahead = Some((6, vec!["Z".to_owned()]));

        hold_release(&mut core, robot, task, line_route(10), 1);
        assert!(judged(&core), "a new route");
        assert_eq!(asked(&core), ahead);

        let mut through_a_stranger = line_route(10);
        through_a_stranger[8] = "X".to_owned();
        core.take_route(robot, task, through_a_stranger, (0.0, 0.0));
        assert!(!judged(&core), "one in its place, through a node unknown");
        assert_eq!(asked(&core), None);
        core.take_route(robot, task, line_route(10), (0.0, 0.0));
        assert!(judged(&core), "and one the graph knows again");

        core.set_overrides(Overrides::from_wire([("node", "N8", false)]));
        assert!(!judged(&core), "a node of it switched off");
        assert_eq!(asked(&core), None);
        core.set_overrides(Overrides::from_wire([("node", "N8", true)]));
        assert!(judged(&core), "and on again");
        assert_eq!(asked(&core), ahead);

        core.set_world(line_graph(8, None), zones.clone());
        assert!(!judged(&core), "a world without its last nodes");
        assert_eq!(asked(&core), None);
        core.set_world(graph.clone(), zones.clone());
        assert!(judged(&core), "the world it was planned on");

        core.reserve_world(parts_of(line_graph(8, None), zones.clone()));
        assert!(core.swap_in_reserved_world());
        assert!(!judged(&core), "the reserved world lent");
        assert!(core.swap_in_reserved_world());
        assert!(judged(&core), "and given back");
        assert_eq!(asked(&core), ahead);

        core.clear_route(robot);
        assert!(core.route_known.is_empty(), "dropped with the route");
    }

    /// A release never ends on a node robots only pass, which the
    /// interference table counts no robot standing on: it is pulled back to
    /// the last node before it a robot may stand on. The route's end and its
    /// floor stay where they are. See ADR-105.
    #[test]
    fn a_release_never_ends_on_a_node_robots_only_pass() {
        let passed = ["N3", "N4", "N9"];
        let nodes = (0..10)
            .map(|i| {
                let mut n = node(&format!("N{i}"), f64::from(i), 0.0);
                if passed.contains(&n.id.as_str()) {
                    n.constraints = vec![node_constraint::NO_STOP.into()];
                }
                n
            })
            .collect();
        let links: Vec<RouteLink> = (1..10)
            .map(|i| RouteLink {
                speed_limit: Some(0.5),
                ..link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}"))
            })
            .collect();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = core_on_line(&graph, Vec::new());
        let route = line_route(10);
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.release_end(&route, 4, 0, &[]),
            2,
            "back past N4 and N3"
        );
        assert_eq!(world.release_end(&route, 5, 0, &[]), 5);
        assert_eq!(world.release_end(&route, 9, 0, &[]), 9, "the route's end");
        assert_eq!(
            world.release_end(&route, 4, 3, &[]),
            3,
            "not below the floor"
        );
        assert_eq!(
            world.release_end(&route, 4, 0, &[(1, 3)]),
            1,
            "nor in a door pass"
        );

        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, route, 1);
        let verdicts = core.gate_traffic(&[releasing(robot, 0.5, 2, task)]);
        assert_eq!(
            released(&verdicts, robot),
            [(1, 2)],
            "three nodes from N2 end on N4"
        );
    }

    /// A robot standing on the link beside a door, facing away from it, is
    /// routed back over the door node before it goes through the door; its
    /// first release reads the door pass where the route runs through the
    /// door, so it is not refused for ending inside one. See ADR-102.
    #[test]
    fn a_drive_back_over_a_door_node_is_released_by_the_pass_itself() {
        let graph = door_graph();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let mut robot = with_drive_said(input(Uuid::new_v4(), 5.0, 0.0, true), true, true);
        robot.theta = std::f64::consts::PI;
        robot.capabilities.add(capability::PIO_RF);
        robot
            .handover
            .announce
            .as_mut()
            .expect("announced")
            .contract_version = ROUTE_WINDOW_CONTRACT;
        let tick = core.begin_tick(&[robot]);
        let spec = &tick
            .dispatches
            .iter()
            .find(|d| d.task_uuid == task)
            .expect("the drive goes out")
            .spec;
        assert_eq!(spec.route, ["D1", "A", "D1", "D2", "B"]);
        assert!(spec.starts_on_link);
        assert_eq!(door_spans(&spec.route, &spec.doors), [(2, 3)]);
        assert_eq!(
            spec.released_until,
            Some(1),
            "at A, short of the door's zone the route comes back into"
        );
    }

    /// A robot that says it holds less than released is sent the latest again,
    /// a second after it first says so and once a second after, not before;
    /// once it holds it, no more.
    #[test]
    fn a_release_the_robot_did_not_get_is_sent_again() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, Vec::new());
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 7);
        core.releases.get_mut(&robot).expect("held").revision = 2;
        let mut short = releasing(robot, 0.5, 1, task);
        short.released_until = Some(3);

        assert!(
            core.resend_releases(std::slice::from_ref(&short), &[])
                .is_empty()
        );
        core.clock.advance(HOLD_RESEND_EVERY_MS - 1).unwrap();
        assert!(
            core.resend_releases(std::slice::from_ref(&short), &[])
                .is_empty()
        );
        core.clock.advance(1).unwrap();
        let again = core.resend_releases(std::slice::from_ref(&short), &[]);
        assert_eq!(
            released(&again, robot),
            [(2, 7)],
            "the latest, its number kept"
        );
        assert!(
            core.resend_releases(std::slice::from_ref(&short), &[])
                .is_empty()
        );

        let mut holding = short;
        holding.released_until = Some(7);
        core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
        assert!(core.resend_releases(&[holding], &[]).is_empty());
    }

    /// After a fleet restart the fleet takes what the robot says it holds as
    /// released, numbers on past it, and only grows it.
    #[test]
    fn a_restarted_fleet_takes_up_what_the_robot_holds() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, Vec::new());
        let (mission, task) = nav_mission_to("N9");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.take_route(robot, task, line_route(10), (0.0, 0.0));

        let mut silent_on_it = releasing(robot, 2.5, 3, task);
        silent_on_it.released_until = None;
        let verdicts = core.gate_traffic(&[silent_on_it]);
        assert!(
            released(&verdicts, robot).is_empty(),
            "nothing said, nothing taken up"
        );
        assert!(!core.releases.contains_key(&robot));

        let mut holding = releasing(robot, 2.5, 3, task);
        holding.released_until = Some(4);
        let verdicts = core.gate_traffic(&[holding]);
        assert_eq!(
            released(&verdicts, robot),
            [(5, 9)],
            "numbered past the index held"
        );
    }

    /// A drive to a robot that drives by releases goes out released only short
    /// of the first zone ahead, traffic not having judged it yet; to an older
    /// robot it goes out whole.
    #[test]
    fn a_drive_goes_out_released_short_of_the_first_zone() {
        let dispatch_to = |contract: u32| {
            let graph = door_graph();
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            );
            core.install_world(door_world("RF"));
            let (mission, task) = nav_mission_to("B");
            core.submit_mission(mission).unwrap();
            let mut robot = input(Uuid::new_v4(), 0.0, 0.0, true);
            robot.capabilities.add(capability::PIO_RF);
            let mut robot = announcing(robot, "b1");
            robot.handover.announce.as_mut().unwrap().contract_version = contract;
            let tick = core.begin_tick(&[robot]);
            tick.dispatches
                .into_iter()
                .find(|d| d.task_uuid == task)
                .expect("the drive goes out")
                .spec
        };
        let spec = dispatch_to(ROUTE_WINDOW_CONTRACT);
        assert_eq!(spec.route, vec!["A", "D1", "D2", "B"]);
        assert_eq!(spec.released_until, Some(0), "short of the door's zone");
        assert_eq!(dispatch_to(DOORS_CONTRACT).released_until, None, "whole");
    }

    /// Outside any zone a release still stops at the node short of the nodes
    /// another robot holds: those a robot ahead was released to and has not
    /// passed, and the node an idle robot stands at.
    #[test]
    fn a_release_stops_short_of_the_nodes_another_robot_holds() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, Vec::new());
        let (robot, ahead, task, ahead_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, robot, task, line_route(10), 1);
        hold_release(&mut core, ahead, ahead_task, line_route(10), 6);
        let verdicts = core.gate_traffic(&[
            releasing(robot, 0.5, 1, task),
            releasing(ahead, 4.5, 5, ahead_task),
        ]);
        assert_eq!(
            released(&verdicts, robot),
            [(1, 3)],
            "short of N4, the node the robot ahead last left"
        );

        let (other, idle, other_task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, other, other_task, line_route(10), 0);
        core.routes.remove(&robot);
        core.routes.remove(&ahead);
        let verdicts = core.gate_traffic(&[
            releasing(other, 0.0, 1, other_task),
            input(idle, 2.0, 0.0, true),
        ]);
        assert_eq!(
            released(&verdicts, other),
            [(1, 1)],
            "short of the idle robot"
        );
    }

    /// A robot holds with its node the nodes that interfere with it: on a line
    /// of nodes 1 m apart, robots 2.1 m long with a 0.3 m field margin reach
    /// two nodes either way, so a release stops two nodes further short of an
    /// idle robot than the node it stands at. A robot's own partners do not
    /// hold it back, and a robot whose footprint is not entered holds only its
    /// node. See ADR-105.
    #[test]
    fn a_release_stops_short_of_the_nodes_that_interfere_with_a_held_one() {
        let carrier = crate::node_pairs::Footprint {
            length_m: 2.1,
            width_m: 1.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let release_past = |footprint: Option<crate::node_pairs::Footprint>,
                            idle_at: Option<f64>| {
            let graph = line_graph(10, None);
            let mut core = core_on_line(&graph, Vec::new());
            let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            hold_release(&mut core, robot, task, line_route(10), 0);
            let mut inputs = vec![releasing(robot, 0.0, 1, task)];
            inputs.extend(idle_at.map(|x| input(idle, x, 0.0, true)));
            for input in &mut inputs {
                input.footprint = footprint;
            }
            released(&core.gate_traffic(&inputs), robot)
        };
        assert_eq!(release_past(None, Some(6.0)), [(1, 5)], "short of N6 only");
        assert_eq!(
            release_past(Some(carrier), Some(6.0)),
            [(1, 3)],
            "short of N4, N6's partner"
        );
        assert_eq!(
            release_past(Some(carrier), None),
            release_past(None, None),
            "its own partners hold nobody back"
        );
    }

    /// A robot beside a node holds it only against the robots it would
    /// interfere with there: a carrier standing at N6 reaches another carrier
    /// at N4, 2 m off, but not a small robot there, so the small one is let on
    /// to N4 and the carrier only to N3. See ADR-105.
    #[test]
    fn a_node_beside_a_robot_is_held_against_the_robots_it_would_reach() {
        let footprint = |length_m, width_m| crate::node_pairs::Footprint {
            length_m,
            width_m,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let release_past = |mover: crate::node_pairs::Footprint| {
            let graph = line_graph(10, None);
            let mut core = core_on_line(&graph, Vec::new());
            let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            hold_release(&mut core, robot, task, line_route(10), 0);
            let mut going = releasing(robot, 0.0, 1, task);
            going.footprint = Some(mover);
            let mut standing = input(idle, 6.0, 0.0, true);
            standing.footprint = Some(footprint(2.1, 1.3));
            released(&core.gate_traffic(&[going, standing]), robot)
        };
        assert_eq!(release_past(footprint(2.1, 1.3)), [(1, 3)], "a carrier");
        assert_eq!(release_past(footprint(0.8, 0.6)), [(1, 4)], "a small robot");
    }

    /// A drive goes out released short of the nodes that interfere with one an
    /// idle robot stands at, on its first tick as on any later one.
    #[test]
    fn a_drive_goes_out_released_short_of_the_partners_of_a_held_node() {
        let carrier = crate::node_pairs::Footprint {
            length_m: 2.1,
            width_m: 1.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let first_release = |footprint| {
            let graph = line_graph(10, None);
            let mut core = core_on_line(&graph, Vec::new());
            let (mission, task) = nav_mission_to("N9");
            core.submit_mission(mission).unwrap();
            let mut robot = announcing(input(Uuid::new_v4(), 0.0, 0.0, true), "b1");
            robot.handover.announce.as_mut().unwrap().contract_version = ROUTE_WINDOW_CONTRACT;
            let mut idle = input(Uuid::new_v4(), 6.0, 0.0, false);
            robot.footprint = footprint;
            idle.footprint = footprint;
            core.begin_tick(&[robot, idle])
                .dispatches
                .into_iter()
                .find(|d| d.task_uuid == task)
                .expect("the drive goes out")
                .spec
                .released_until
        };
        assert_eq!(first_release(None), Some(5), "short of N6");
        assert_eq!(first_release(Some(carrier)), Some(3), "short of N4");
    }

    /// A robot let onto a curve holds the node off it that its bulge reaches
    /// from the tick it is let on: a robot judged after it in that tick is not
    /// let drive to the node, whichever of the two is judged first. The robot
    /// stands at the curve's start, let drive that far and no further, so its
    /// release grows by the curve alone. Held only from the next tick, the
    /// node would look free to the second robot, which would come to stand in
    /// the way of the first on the curve while waiting for the node the curve
    /// ends at. The graph is that of
    /// `a_curve_and_a_node_its_bulge_reaches_are_held_as_one`. See ADR-105.
    #[test]
    fn a_curve_let_on_holds_the_node_beside_it_within_the_tick() {
        use probe_fleet_interface::{AnnouncedDrive, Kinematics};
        let half_circle =
            probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
        let nodes = vec![
            node("S0", 95.0, 1.0),
            node("S", 95.0, 5.0),
            node("E", 95.0, 9.0),
            node("W", 91.0, 9.0),
            node("C", 98.0, 9.0),
            node("C2", 101.0, 9.0),
        ];
        let links = vec![
            link("S0S", "S0", "S"),
            RouteLink {
                trajectory: Some(half_circle),
                ..link("SE", "S", "E")
            },
            link("EW", "E", "W"),
            link("C2C", "C2", "C"),
            link("CE", "C", "E"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let route = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let carrier = crate::node_pairs::Footprint {
            length_m: 2.1,
            width_m: 1.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let driving = |robot, (x, y): (f64, f64), next, task| {
            let mut robot = handed_over(input(robot, x, y, false), ROUTE_WINDOW_CONTRACT, &[]);
            robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
                kinematics: Kinematics::Differential,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves: true,
                joins_links: false,
            });
            robot.route_next = Some(next);
            robot.reported_executing = Some(task);
            robot.footprint = Some(carrier);
            robot
        };
        for curve_first in [true, false] {
            let mut core = core_on_line(&graph, Vec::new());
            let (a, b, a_task, b_task) = (
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
            );
            hold_release(&mut core, a, a_task, route(&["S0", "S", "E"]), 1);
            hold_release(&mut core, b, b_task, route(&["C2", "C", "E", "W"]), 0);
            let on_curve = driving(a, (95.0, 5.0), 2, a_task);
            let on_lane = driving(b, (101.0, 9.0), 1, b_task);
            let inputs = if curve_first {
                [on_curve, on_lane]
            } else {
                [on_lane, on_curve]
            };
            let verdicts = core.gate_traffic(&inputs);
            let (a_let, b_let) = (released(&verdicts, a), released(&verdicts, b));
            let onto_curve = a_let.iter().any(|(_, until)| *until >= 2);
            let to_the_node = b_let.iter().any(|(_, until)| *until >= 1);
            assert!(
                !(onto_curve && to_the_node),
                "curve first = {curve_first}: both let on, the curve {a_let:?} and the node {b_let:?}"
            );
            assert!(
                onto_curve || to_the_node,
                "curve first = {curve_first}: neither let on, {a_let:?} and {b_let:?}"
            );
        }
    }

    /// A robot driving a curve holds the node off it that its bulge reaches,
    /// and a robot on that node keeps others off the curve: the half circle
    /// `S`–`E` bulges east, and `C`, 3 m east of `E`, lies clear of `E` but in
    /// the way of the curve's crown. Neither robot is let on while the other
    /// holds its part; robots whose footprint is not entered are. See ADR-105.
    #[test]
    fn a_curve_and_a_node_its_bulge_reaches_are_held_as_one() {
        use probe_fleet_interface::{AnnouncedDrive, Kinematics};
        let half_circle =
            probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
        let nodes = vec![
            node("S", 95.0, 5.0),
            node("E", 95.0, 9.0),
            node("W", 91.0, 9.0),
            node("C", 98.0, 9.0),
            node("C2", 101.0, 9.0),
        ];
        let links = vec![
            RouteLink {
                trajectory: Some(half_circle),
                ..link("SE", "S", "E")
            },
            link("EW", "E", "W"),
            link("C2C", "C2", "C"),
            link("CE", "C", "E"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let route = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let carrier = crate::node_pairs::Footprint {
            length_m: 2.1,
            width_m: 1.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let sized = |mut robot: RobotInput, footprint| {
            robot.footprint = footprint;
            robot
        };
        let driving = |robot, (x, y): (f64, f64), next, task, footprint| {
            let mut robot = handed_over(input(robot, x, y, false), ROUTE_WINDOW_CONTRACT, &[]);
            robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
                kinematics: Kinematics::Differential,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves: true,
                joins_links: false,
            });
            robot.route_next = Some(next);
            robot.reported_executing = Some(task);
            sized(robot, footprint)
        };

        // `a` rounds the curve to `E`; `b` comes along the lane to `C`.
        let lane_behind_curve = |footprint| {
            let mut core = core_on_line(&graph, Vec::new());
            let (a, b, a_task, b_task) = (
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
            );
            hold_release(&mut core, a, a_task, route(&["S", "E", "W"]), 1);
            hold_release(&mut core, b, b_task, route(&["C2", "C", "E", "W"]), 0);
            let inputs = [
                driving(a, (95.0, 5.0), 1, a_task, footprint),
                driving(b, (101.0, 9.0), 1, b_task, footprint),
            ];
            let verdicts = core.gate_traffic(&inputs);
            (
                released(&verdicts, b),
                core.node_waits.get(&b).map(|w| w.holders.clone()),
                a,
            )
        };
        let (b_released, _, _) = lane_behind_curve(None);
        assert_eq!(b_released, [(1, 1)], "without footprints, on to C");
        let (b_released, waits, a) = lane_behind_curve(Some(carrier));
        assert!(b_released.is_empty(), "held at C2: {b_released:?}");
        assert_eq!(waits, Some(vec![a]), "waiting for the robot on the curve");

        // `b` stands at `C`; `a` is to round the curve.
        let curve_beside_robot = |footprint| {
            let mut core = core_on_line(&graph, Vec::new());
            let (a, b, a_task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            hold_release(&mut core, a, a_task, route(&["S", "E", "W"]), 0);
            let inputs = [
                driving(a, (95.0, 5.0), 1, a_task, footprint),
                sized(input(b, 98.0, 9.0, true), footprint),
            ];
            released(&core.gate_traffic(&inputs), a)
        };
        assert_eq!(
            curve_beside_robot(None),
            [(1, 2)],
            "without footprints, round it"
        );
        assert!(curve_beside_robot(Some(carrier)).is_empty(), "held at S");
    }

    /// A robot paused on a curve for a robot standing on a node its bulge
    /// reaches is let go once it is past the stretch where the two meet, though
    /// the other still stands there: the shadow judges the way it has still to
    /// go, not the whole curve. Short of that stretch, it stays paused. Held to
    /// the curve's end, it would stand for good beside one waiting for the node
    /// the curve ends at. The graph is that of
    /// `a_curve_and_a_node_its_bulge_reaches_are_held_as_one`. See ADR-105.
    #[test]
    fn a_robot_paused_on_a_curve_is_let_go_past_the_stretch_beside_a_robot() {
        use probe_fleet_interface::{AnnouncedDrive, Kinematics};
        let half_circle =
            probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
        let nodes = vec![
            node("S0", 95.0, 1.0),
            node("S", 95.0, 5.0),
            node("E", 95.0, 9.0),
            node("W", 91.0, 9.0),
            node("C", 98.0, 9.0),
            node("C2", 101.0, 9.0),
        ];
        let links = vec![
            link("S0S", "S0", "S"),
            RouteLink {
                trajectory: Some(half_circle),
                ..link("SE", "S", "E")
            },
            link("EW", "E", "W"),
            link("C2C", "C2", "C"),
            link("CE", "C", "E"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let carrier = crate::node_pairs::Footprint {
            length_m: 2.1,
            width_m: 1.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        // `a` stands paused `degrees` round the half circle about (95, 7) from
        // `S`, let on to `E`, the end of its route; `b` stands at `C`.
        let still_paused = |degrees: f64| {
            let mut core = core_on_line(&graph, Vec::new());
            let (a, b, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            core.wait_moves.insert(
                a,
                ParkMove {
                    task,
                    node: "E".to_owned(),
                    accepted: true,
                    keeps_off_ends: false,
                },
            );
            let route = ["S0", "S", "E"].map(str::to_owned).to_vec();
            hold_release(&mut core, a, task, route, 2);
            core.shadow_paused.insert(a, vec![b]);
            let (sin, cos) = (degrees - 90.0_f64).to_radians().sin_cos();
            let mut on_curve = handed_over(
                input(
                    a,
                    2.0f64.mul_add(cos, 95.0),
                    2.0f64.mul_add(sin, 7.0),
                    false,
                ),
                ROUTE_WINDOW_CONTRACT,
                &[],
            );
            on_curve
                .handover
                .announce
                .as_mut()
                .expect("announced")
                .drive = Some(AnnouncedDrive {
                kinematics: Kinematics::Differential,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves: true,
                joins_links: false,
            });
            on_curve.route_next = Some(2);
            on_curve.reported_task = Some(task);
            on_curve.reported_executing = Some(task);
            on_curve.released_until = Some(2);
            on_curve.footprint = Some(carrier);
            on_curve.paused = true;
            let standing = RobotInput {
                footprint: Some(carrier),
                ..input(b, 98.0, 9.0, true)
            };
            let d = core.begin_tick(&[on_curve, standing]);
            let paused = core.shadow_paused.contains_key(&a);
            assert_eq!(
                paused,
                !sent_to(&d, a, &Interrupt::Resume),
                "{degrees}°: {:?}",
                d.interrupts
            );
            paused
        };
        assert!(still_paused(30.0), "short of the crown");
        assert!(!still_paused(175.0), "past it");
    }

    /// A robot held short of a node is not let stand beside it either, or it
    /// would hold the node it waits for: two rows driven opposite ways, joined
    /// by a two-way lane `N49`–`N50`, and `N60` beside the corner `N50`. With
    /// `a` standing at `N49`, the lane's other end, `b` coming to go down the
    /// lane waits at `N69`, not `N60`; once `a` has work through `N50` it is let
    /// out that way. Stood at `N60`, `b` would hold `N50` while waiting for the
    /// lane `a` holds to leave by it. See ADR-105.
    #[test]
    fn a_robot_held_short_of_a_node_is_not_let_stand_beside_it() {
        let nodes = vec![
            node("N40", 0.0, 4.0),
            node("N50", 3.0, 4.0),
            node("N60", 5.5, 4.0),
            node("N69", 8.0, 4.0),
            node("N39", 0.0, 0.0),
            node("N49", 3.0, 0.0),
            node("N59", 5.5, 0.0),
        ];
        let mut links = vec![
            link("L69", "N69", "N60"),
            link("L60", "N60", "N50"),
            link("L50", "N50", "N40"),
            link("L39", "N39", "N49"),
            link("L49", "N49", "N59"),
        ];
        links.extend(two_way("C", "N49", "N50"));
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let down: Vec<String> = ["N69", "N60", "N50", "N49", "N59"]
            .map(str::to_owned)
            .to_vec();
        let out: Vec<String> = ["N49", "N50", "N40"].map(str::to_owned).to_vec();
        let at = |robot, (x, y): (f64, f64), next, task| {
            let mut input = handed_over(input(robot, x, y, false), ROUTE_WINDOW_CONTRACT, &[]);
            input.route_next = Some(next);
            input.reported_executing = Some(task);
            input
        };
        let run = |sized: fn(RobotInput) -> RobotInput| {
            let mut core = core_on_line(&graph, Vec::new());
            let (a, b, a_task, b_task) = (
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
            );
            hold_release(&mut core, b, b_task, down.clone(), 0);
            let b_at = sized(at(b, (8.0, 4.0), 1, b_task));
            let standing = sized(input(a, 3.0, 0.0, true));
            let b_released = released(&core.gate_traffic(&[standing, b_at.clone()]), b);
            hold_release(&mut core, a, a_task, out.clone(), 0);
            let a_at = sized(at(a, (3.0, 0.0), 1, a_task));
            let a_released = released(&core.gate_traffic(&[a_at, b_at]), a);
            (b_released, a_released)
        };
        let (b_released, _) = run(|i| i);
        assert_eq!(b_released, [(1, 1)], "without footprints, to N60");
        let (b_released, a_released) = run(carrier);
        assert!(b_released.is_empty(), "held at N69: {b_released:?}");
        assert_eq!(a_released, [(1, 2)], "a leaves through N50");

        // Already stood at N60 (a release is never taken back), `b` and `a` wait
        // in a ring; a way round for `a` keeps off N60 and the N50 `b` holds
        // beside it, not N60 alone, which `a` does not drive through.
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, a_task, b_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, b, b_task, down.clone(), 1);
        hold_release(&mut core, a, a_task, out.clone(), 0);
        let inputs = [
            carrier(at(a, (3.0, 0.0), 1, a_task)),
            carrier(at(b, (5.5, 4.0), 2, b_task)),
        ];
        core.traffic(&inputs);
        assert!(core.same_ring(a, b), "a ring: {:?}", core.node_waits);
        let off = core
            .standing_in_the_way(a, &inputs)
            .expect("b stands in a's way");
        assert_eq!(off, BTreeSet::from(["N50".to_owned(), "N60".to_owned()]));

        // A drive for `b` goes out held at N69 as well, and planning counts
        // N59, beside the corner `a` stands at, among the nodes `a` keeps.
        let first_release = |sized: fn(RobotInput) -> RobotInput| {
            let mut core = core_on_line(&graph, Vec::new());
            let (mission, task) = nav_mission_to("N59");
            core.submit_mission(mission).unwrap();
            let mut b_at = announcing(input(b, 8.0, 4.0, true), "b1");
            b_at.handover.announce.as_mut().unwrap().contract_version = ROUTE_WINDOW_CONTRACT;
            let inputs = [sized(b_at), sized(input(a, 3.0, 0.0, false))];
            let spec = core
                .begin_tick(&inputs)
                .dispatches
                .into_iter()
                .find(|d| d.task_uuid == task)
                .expect("the drive goes out")
                .spec;
            (spec.released_until, core.standing_nodes(b, &inputs))
        };
        assert_eq!(
            first_release(|i| i).0,
            Some(1),
            "without footprints, to N60"
        );
        let (until, standing) = first_release(carrier);
        assert_eq!(until, Some(0), "held at N69");
        assert!(standing.contains("N59"), "{standing:?}");
    }

    /// Two robots whose routes meet at a node are not both let drive to it in
    /// one tick: the one judged first takes it and the other stops short.
    #[test]
    fn two_routes_meeting_at_a_node_are_not_both_released_to_it() {
        let mut nodes: Vec<RouteNode> = (0..10)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        nodes.push(node("S0", 4.0, -1.0));
        let mut links: Vec<RouteLink> = (1..10)
            .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
            .collect();
        links.push(link("LS", "S0", "N4"));
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let side: Vec<String> = std::iter::once("S0".to_owned())
            .chain((4..10).map(|i| format!("N{i}")))
            .collect();
        let (a, b, a_task, b_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        let on_side = |b_task| {
            let mut b_at = handed_over(input(b, 4.0, -1.0, false), ROUTE_WINDOW_CONTRACT, &[]);
            b_at.route_next = Some(1);
            b_at.reported_executing = Some(b_task);
            b_at
        };

        let mut core = core_on_line(&graph, Vec::new());
        hold_release(&mut core, a, a_task, line_route(10), 1);
        hold_release(&mut core, b, b_task, side.clone(), 0);
        let verdicts = core.gate_traffic(&[releasing(a, 0.5, 1, a_task), on_side(b_task)]);
        assert_eq!(released(&verdicts, a), [(1, 7)]);
        assert!(
            released(&verdicts, b).is_empty(),
            "N4 is taken: {verdicts:?}"
        );

        let mut core = core_on_line(&graph, Vec::new());
        hold_release(&mut core, a, a_task, line_route(10), 1);
        hold_release(&mut core, b, b_task, side, 0);
        let verdicts = core.gate_traffic(&[on_side(b_task), releasing(a, 0.5, 1, a_task)]);
        assert_eq!(released(&verdicts, b), [(1, 6)]);
        assert_eq!(released(&verdicts, a), [(1, 3)], "short of N4");
    }

    /// Two zones meeting with no node outside both between them are asked for
    /// together from the node short of the first, so a robot never waits
    /// inside one for the other; with a node between, each is asked for on its
    /// own.
    #[test]
    fn zones_meeting_with_no_node_between_are_held_together() {
        let graph = line_graph(10, None);
        let abutting = vec![square_zone("Z1", 3.5, 5.5), square_zone("Z2", 5.5, 7.5)];
        let mut core = core_on_line(&graph, abutting);
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.route_entries(&line_route(10), 0.5, 0.0, &[], 1, usize::MAX),
            [(3, vec!["Z1".to_owned(), "Z2".to_owned()])]
        );

        let (robot, holder, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 1);
        let verdicts = core.gate_traffic(&[
            releasing(robot, 0.5, 1, task),
            input(holder, 6.0, 0.0, false),
        ]);
        assert_eq!(
            released(&verdicts, robot),
            [(1, 3)],
            "short of Z1 while Z2 is held"
        );

        let apart = vec![square_zone("Z1", 3.5, 4.5), square_zone("Z2", 5.5, 6.5)];
        let core = core_on_line(&graph, apart);
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.route_entries(&line_route(10), 0.5, 0.0, &[], 1, usize::MAX),
            [(3, vec!["Z1".to_owned()]), (5, vec!["Z2".to_owned()])]
        );
    }

    /// A path meets a zone's box where it touches the zone's edge, within the
    /// box's slack too, and not past it; a lone point inside meets it.
    #[test]
    fn a_path_meets_a_zone_s_box_only_where_it_could_touch_the_zone() {
        let around = ZoneBox::around(&square_zone("Z", 0.0, 10.0).polygon);
        let half = ZONE_BOX_SLACK_M / 2.0;
        let past = ZONE_BOX_SLACK_M * 2.0;
        assert!(around.meets(&[[-5.0, 0.0], [0.0, 0.0]]), "touches the edge");
        assert!(
            around.meets(&[[-5.0, 0.0], [-half, 0.0]]),
            "within the slack"
        );
        assert!(
            !around.meets(&[[-5.0, 0.0], [-past, 0.0]]),
            "past the slack"
        );
        assert!(!around.meets(&[[-5.0, 20.0], [-1.0, 20.0]]), "beside it");
        assert!(around.meets(&[[5.0, 0.0]]), "a lone point inside");
    }

    /// The zones a route enters are read no further than the first listed at
    /// or past the node asked for: every listing short of it is the whole
    /// route's, zones met together included.
    #[test]
    fn a_route_s_zones_are_read_no_further_than_asked() {
        let graph = line_graph(10, None);
        let route = line_route(10);
        let apart = vec![square_zone("Z1", 3.5, 4.5), square_zone("Z2", 5.5, 6.5)];
        let core = core_on_line(&graph, apart);
        let world = core.world.as_ref().expect("a world");
        let z1 = (3, vec!["Z1".to_owned()]);
        let z2 = (5, vec!["Z2".to_owned()]);
        assert_eq!(
            world.route_entries(&route, 0.5, 0.0, &[], 1, 3),
            std::slice::from_ref(&z1)
        );
        assert_eq!(
            world.route_entries(&route, 0.5, 0.0, &[], 1, 4),
            [z1.clone(), z2.clone()]
        );
        assert_eq!(world.route_entries(&route, 0.5, 0.0, &[], 1, 6), [z1, z2]);

        let abutting = vec![square_zone("Z1", 3.5, 5.5), square_zone("Z2", 5.5, 7.5)];
        let core = core_on_line(&graph, abutting);
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.route_entries(&route, 0.5, 0.0, &[], 1, 4),
            [(3, vec!["Z1".to_owned(), "Z2".to_owned()])],
            "Z2 met short of the node asked for joins Z1"
        );
    }

    /// A robot let into a zone is let on to the first node past it, and is not
    /// let in while another robot holds that node: let in, it could not leave,
    /// and the robot at the node could not come in. The one held out is kept
    /// with the node for the stall alarm.
    #[test]
    fn a_robot_is_let_into_a_zone_only_with_its_way_out() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
        let (robot, waiter, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 1);
        let at = releasing(robot, 0.5, 1, task);

        let verdicts = core.gate_traffic(&[at.clone(), input(waiter, 6.0, 0.0, true)]);
        assert_eq!(released(&verdicts, robot), [(1, 3)], "short of the zone");
        let wait = core.node_waits.get(&robot).expect("kept with the node");
        assert_eq!(wait.node, "N6");
        assert_eq!(wait.holders, [waiter]);
        assert!(!wait.kind.lane());

        let verdicts = core.gate_traffic(std::slice::from_ref(&at));
        assert_eq!(released(&verdicts, robot), [(2, 7)], "through, past N6");
        assert!(core.node_waits.is_empty());
    }

    /// Of two robots in a row at a zone's edge, the one behind does not ask for
    /// the zone, whichever is judged first: it cannot drive to the node short of
    /// it, where the one ahead stands, and granted it would hold the zone while
    /// that one waits to come in.
    #[test]
    fn a_robot_behind_another_at_a_zone_does_not_ask_for_it() {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
        let (behind, ahead, behind_task, ahead_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, behind, behind_task, line_route(10), 2);
        hold_release(&mut core, ahead, ahead_task, line_route(10), 3);
        let verdicts = core.gate_traffic(&[
            releasing(behind, 1.5, 2, behind_task),
            releasing(ahead, 3.0, 4, ahead_task),
        ]);
        assert_eq!(released(&verdicts, ahead), [(1, 9)], "into the zone and on");
        assert!(released(&verdicts, behind).is_empty(), "{verdicts:?}");
        assert!(
            !core.traffic_waits.contains_key(&behind),
            "it asked for nothing"
        );
        let wait = core.node_waits.get(&behind).expect("kept with the node");
        assert_eq!(wait.node, "N3");
        assert_eq!(wait.holders, [ahead]);
    }

    /// A robot whose way out of a zone another robot stands on does not ask
    /// for the zone, whichever is judged first: granted, it would hold the zone
    /// while it could not go in, and keep out one whose way out is clear.
    #[test]
    fn a_robot_with_its_way_out_held_does_not_ask_for_the_zone() {
        let mut nodes: Vec<RouteNode> = (0..10)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        nodes.push(node("S0", 4.0, -6.0));
        nodes.push(node("S1", 4.0, 6.0));
        let mut links: Vec<RouteLink> = (1..10)
            .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
            .collect();
        links.push(link("LS0", "S0", "N4"));
        links.push(link("LS1", "N4", "S1"));
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
        let (held, across, idle) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let (held_task, across_task) = (Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, held, held_task, line_route(10), 1);
        let across_route = ["S0", "N4", "S1"].map(str::to_owned).to_vec();
        hold_release(&mut core, across, across_task, across_route, 0);
        let mut across_at = releasing(across, 4.0, 1, across_task);
        across_at.position = (4.0, -6.0);
        let verdicts = core.gate_traffic(&[
            releasing(held, 0.5, 1, held_task),
            across_at,
            input(idle, 6.0, 0.0, true),
        ]);
        assert_eq!(released(&verdicts, across), [(1, 2)], "through the zone");
        assert_eq!(released(&verdicts, held), [(1, 3)], "short of the zone");
        let wait = core.node_waits.get(&held).expect("kept with its way out");
        assert_eq!(wait.node, "N6");
        assert_eq!(wait.holders, [idle]);
    }

    /// A robot's way out of a zone is judged once a tick, with what the robots
    /// judged before it were let drive to that tick: one whose way out another
    /// was just let onto, to stand there once done, neither asks for the zone
    /// nor is granted it, and one let in first keeps its way out from the robot
    /// after it.
    #[test]
    fn a_way_out_let_to_another_robot_this_tick_holds_the_zone_back() {
        let mut nodes: Vec<RouteNode> = (0..10)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        nodes.push(node("R", 6.0, -6.0));
        nodes.push(node("S", 6.0, 6.0));
        let mut links: Vec<RouteLink> = (1..10)
            .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
            .collect();
        links.push(link("LR", "R", "N6"));
        links.push(link("LS", "N6", "S"));
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let (into, past) = (Uuid::new_v4(), Uuid::new_v4());
        let (into_task, past_task) = (Uuid::new_v4(), Uuid::new_v4());
        let past_route = ["R", "N6"].map(str::to_owned).to_vec();
        let past_at = || {
            let mut at = releasing(past, 6.0, 1, past_task);
            at.position = (6.0, -6.0);
            at
        };
        let core_with_both = || {
            let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
            hold_release(&mut core, into, into_task, line_route(10), 1);
            hold_release(&mut core, past, past_task, past_route.clone(), 0);
            core
        };

        // Held short of `N6` the tick before, `past` has waited longer and is
        // taken first.
        let mut core = core_with_both();
        core.node_waits.insert(
            past,
            NodeWait {
                node: "N6".to_owned(),
                holders: Vec::new(),
                kind: WaitKind::Node,
            },
        );
        let verdicts = core.gate_traffic(&[past_at(), releasing(into, 0.5, 1, into_task)]);
        assert_eq!(released(&verdicts, past), [(1, 1)], "onto N6");
        assert_eq!(released(&verdicts, into), [(1, 3)], "short of the zone");
        assert!(!core.last_grant.contains_key(&into), "not granted the zone");
        let wait = core.node_waits.get(&into).expect("kept with its way out");
        assert_eq!(wait.node, "N6");
        assert_eq!(wait.holders, [past]);

        let mut core = core_with_both();
        let verdicts = core.gate_traffic(&[releasing(into, 0.5, 1, into_task), past_at()]);
        assert_eq!(released(&verdicts, into), [(1, 7)], "through, past N6");
        assert!(released(&verdicts, past).is_empty(), "{verdicts:?}");
        let wait = core.node_waits.get(&past).expect("kept with the node");
        assert_eq!(wait.node, "N6");
        assert_eq!(wait.holders, [into]);
    }

    /// A line `N0` to `N9`, and a link from `B` merging into it at `N4`.
    fn merging_line() -> RouteGraph {
        let mut nodes: Vec<RouteNode> = (0..10)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        nodes.push(node("B", 4.0, -6.0));
        let mut links: Vec<RouteLink> = (1..10)
            .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
            .collect();
        links.push(link("LB", "B", "N4"));
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    /// A robot held short of `N4`, standing at `N3`, and one held short of it
    /// at `B` after it, while a robot stands on `N4`: the first keeps its place
    /// through a tick it is not judged waiting, as when its report lags, and
    /// takes `N4` first once the robot standing there has gone. See ADR-103.
    #[test]
    fn a_robot_keeps_its_place_for_a_node_through_a_tick_it_is_not_judged_waiting() {
        let graph = merging_line();
        let (held, coming, standing) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let (held_task, coming_task) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = core_on_line(&graph, Vec::new());
        hold_release(&mut core, held, held_task, line_route(10), 3);
        let coming_route = ["B", "N4", "N5"].map(str::to_owned).to_vec();
        hold_release(&mut core, coming, coming_task, coming_route, 0);
        let coming_at = || {
            let mut at = releasing(coming, 4.0, 1, coming_task);
            at.position = (4.0, -6.0);
            at
        };
        let tick = |core: &mut FleetCore, standing_at: (f64, f64)| {
            core.gate_traffic(&[
                coming_at(),
                releasing(held, 3.0, 4, held_task),
                input(standing, standing_at.0, standing_at.1, true),
            ])
        };
        core.node_waits.insert(
            held,
            NodeWait {
                node: "N4".to_owned(),
                holders: vec![standing],
                kind: WaitKind::Node,
            },
        );
        tick(&mut core, (4.0, 0.0));
        core.node_waits.remove(&held);
        tick(&mut core, (4.0, 0.0));
        let verdicts = tick(&mut core, (20.0, 20.0));
        assert!(!released(&verdicts, held).is_empty(), "{verdicts:?}");
        assert!(released(&verdicts, coming).is_empty(), "{verdicts:?}");
    }

    /// A robot held short of a merging node `N4` the tick before is taken
    /// before one coming to it from `B`, whatever order they come in: taken in
    /// that order alone, the one from `B` would take the node first, and one
    /// that meets a steady stream there would wait as long as it lasts. With no
    /// wait before, they are taken as they come. See ADR-103.
    #[test]
    fn a_robot_held_short_of_a_merging_node_takes_it_before_one_coming_to_it() {
        let graph = merging_line();
        let (held, coming) = (Uuid::new_v4(), Uuid::new_v4());
        let (held_task, coming_task) = (Uuid::new_v4(), Uuid::new_v4());
        let coming_at = || {
            let mut at = releasing(coming, 4.0, 1, coming_task);
            at.position = (4.0, -6.0);
            at
        };
        let core_with_both = || {
            let mut core = core_on_line(&graph, Vec::new());
            hold_release(&mut core, held, held_task, line_route(10), 3);
            let coming_route = ["B", "N4"].map(str::to_owned).to_vec();
            hold_release(&mut core, coming, coming_task, coming_route, 0);
            core
        };

        let mut core = core_with_both();
        let verdicts = core.gate_traffic(&[coming_at(), releasing(held, 3.0, 4, held_task)]);
        assert_eq!(released(&verdicts, coming), [(1, 1)], "as they come");
        assert!(released(&verdicts, held).is_empty(), "{verdicts:?}");

        let mut core = core_with_both();
        core.node_waits.insert(
            held,
            NodeWait {
                node: "N4".to_owned(),
                holders: Vec::new(),
                kind: WaitKind::Node,
            },
        );
        let verdicts = core.gate_traffic(&[coming_at(), releasing(held, 3.0, 4, held_task)]);
        assert!(!released(&verdicts, held).is_empty(), "{verdicts:?}");
        assert!(released(&verdicts, coming).is_empty(), "{verdicts:?}");
        let wait = core.node_waits.get(&coming).expect("held short of N4");
        assert_eq!(wait.node, "N4");
        assert_eq!(wait.holders, [held]);
    }

    /// A route that first touches a zone at a node on its edge leaves the zone
    /// past the nodes inside, not at that node: a robot is not let in while
    /// another holds the node it truly leaves by, so it never waits inside.
    #[test]
    fn a_zone_entered_at_a_node_on_its_edge_is_left_past_its_inner_nodes() {
        let nodes: Vec<RouteNode> = (0..10)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        let links: Vec<RouteLink> = (1..10)
            .map(|i| link(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i - 1)))
            .collect();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        // N6 lies on the zone's far edge, which reads as outside it.
        let mut core = core_on_line(&graph, vec![square_zone("Z", 3.0, 6.0)]);
        let route: Vec<String> = (0..10).rev().map(|i| format!("N{i}")).collect();
        let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, route, 1);
        let verdicts =
            core.gate_traffic(&[releasing(robot, 8.5, 1, task), input(idle, 2.0, 0.0, true)]);
        assert_eq!(
            released(&verdicts, robot),
            [(1, 2)],
            "short of the zone at N7"
        );
        let wait = core.node_waits.get(&robot).expect("kept with the node");
        assert_eq!(wait.node, "N2", "the way out");
        assert_eq!(wait.holders, [idle]);
    }

    /// A line `N0` – `N12` of links driven both ways, one metre apart, and `S`
    /// below `N12` with a one-way link onto it.
    fn lane_graph() -> RouteGraph {
        let mut nodes: Vec<RouteNode> = (0..13)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        nodes.push(node("S", 12.0, -1.0));
        let mut links: Vec<RouteLink> = (1..13)
            .flat_map(|i| two_way(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
            .collect();
        links.push(link("LS", "S", "N12"));
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    /// A run of links driven both ways is one lane up to the nodes where
    /// another way joins or the run ends; a one-way link is on no lane.
    #[test]
    fn a_lane_runs_between_the_nodes_where_other_ways_join() {
        let lanes = Lanes::of(&lane_graph());
        assert_eq!(lanes.link("N0", "N1"), Some((0, true)));
        assert_eq!(lanes.link("N12", "N11"), Some((0, false)));
        assert_eq!(lanes.link("S", "N12"), None);
        assert_eq!(lanes.inner.len(), 11, "N1 to N11");
        assert!(!lanes.inner.contains_key("N12"), "S joins it there");
    }

    /// A lane a robot drives one way is let go the same way only: a robot
    /// behind follows it in, one coming the other way is held short of the
    /// node the lane starts at, and kept with it for the stall alarm.
    #[test]
    fn a_lane_is_driven_one_way_at_a_time() {
        let graph = lane_graph();
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let (a_task, b_task, c_task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let ahead: Vec<String> = (2..13).map(|i| format!("N{i}")).collect();
        let back: Vec<String> = std::iter::once("S".to_owned())
            .chain((0..13).rev().map(|i| format!("N{i}")))
            .collect();
        hold_release(&mut core, a, a_task, ahead, 1);
        hold_release(&mut core, b, b_task, back, 0);
        hold_release(
            &mut core,
            c,
            c_task,
            (0..13).map(|i| format!("N{i}")).collect(),
            0,
        );
        let mut b_at = handed_over(input(b, 12.0, -1.0, false), ROUTE_WINDOW_CONTRACT, &[]);
        b_at.route_next = Some(1);
        b_at.reported_executing = Some(b_task);

        let verdicts = core.gate_traffic(&[
            b_at,
            releasing(a, 2.5, 1, a_task),
            releasing(c, 0.0, 1, c_task),
        ]);
        assert!(released(&verdicts, b).is_empty(), "{verdicts:?}");
        assert_eq!(released(&verdicts, a), [(1, 7)]);
        assert_eq!(released(&verdicts, c), [(1, 1)], "behind a, the same way");
        let wait = core.node_waits.get(&b).expect("kept with the lane");
        assert!(wait.kind.lane());
        assert_eq!(wait.node, "N12");
        assert!(wait.holders.contains(&a));
    }

    /// A robot is not let onto the node a lane starts at, the lane next, while
    /// another robot stands at the lane's far end: should that one come back
    /// through the lane, each would wait at its end for the other's node. It
    /// waits short of the lane with that robot named instead.
    #[test]
    fn a_lane_is_entered_only_while_its_far_end_is_clear() {
        let mut nodes: Vec<RouteNode> = (0..13)
            .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
            .collect();
        nodes.push(node("P0", -2.0, 0.0));
        nodes.push(node("P1", -1.0, 0.0));
        let mut links: Vec<RouteLink> = (1..13)
            .flat_map(|i| two_way(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
            .collect();
        links.push(link("LP0", "P0", "P1"));
        links.push(link("LP1", "P1", "N0"));
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let route: Vec<String> = ["P0", "P1"]
            .into_iter()
            .map(str::to_owned)
            .chain((0..13).map(|i| format!("N{i}")))
            .collect();
        let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());

        let mut core = core_on_line(&graph, Vec::new());
        hold_release(&mut core, robot, task, route.clone(), 0);
        let mut at = releasing(robot, 0.0, 1, task);
        at.position = (-2.0, 0.0);
        let verdicts = core.gate_traffic(&[at.clone(), input(idle, 12.0, 0.0, true)]);
        assert_eq!(released(&verdicts, robot), [(1, 1)], "short of N0");
        let wait = core.node_waits.get(&robot).expect("kept with the lane");
        assert!(wait.kind.lane());
        assert_eq!(wait.node, "N0");
        assert_eq!(wait.holders, [idle]);

        let mut core = core_on_line(&graph, Vec::new());
        hold_release(&mut core, robot, task, route, 0);
        let verdicts = core.gate_traffic(std::slice::from_ref(&at));
        assert_eq!(released(&verdicts, robot), [(1, 7)], "into the lane");
    }

    /// Two docks' entry nodes `E1` and `E2` at either end of a one-link lane,
    /// each with its own one-way way out: `E2` on to `G`, `E1` round by `O1`
    /// and `P` to `G` when `round` is set.
    fn entry_pair_graph(round: bool) -> RouteGraph {
        let mut nodes = vec![
            node("E1", 0.0, 0.0),
            node("E2", 4.0, 0.0),
            node("G", 8.0, 0.0),
        ];
        let mut links: Vec<RouteLink> = two_way("L", "E1", "E2").into();
        links.push(link("E2G", "E2", "G"));
        if round {
            nodes.push(node("O1", 0.0, -4.0));
            nodes.push(node("P", 8.0, -4.0));
            links.push(link("E1O1", "E1", "O1"));
            links.push(link("O1P", "O1", "P"));
            links.push(link("PG", "P", "G"));
        }
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    /// The route planned for `robot` at `E1` to `G`, with `other` in `inputs`.
    fn route_from_e1(core: &mut FleetCore, robot: Uuid, other: RobotInput) -> Vec<String> {
        let spec = TaskSpec::new(Uuid::new_v4(), "navigate").with_target(TaskBinding::node("G"));
        let inputs = [input(robot, 0.0, 0.0, true), other];
        core.plan_and_attach_route(robot, spec, &inputs).route
    }

    /// A dispatch keeps round a lane whose far end another robot stands at,
    /// where there is a way round: routed through it, the robot would wait at
    /// the lane's start, and the two finishing work at either end with the
    /// other's node next would each wait for the other. With no way round it is
    /// routed through the lane to wait there. A robot driving through the far
    /// end does not stand there.
    #[test]
    fn a_dispatch_keeps_round_a_lane_whose_far_end_a_robot_stands_at() {
        let (robot, other, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());

        let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
        assert_eq!(
            route_from_e1(&mut core, robot, input(other, 9.0, 9.0, true)),
            ["E1", "E2", "G"],
            "the lane, nobody at its far end"
        );

        let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
        assert_eq!(
            route_from_e1(&mut core, robot, input(other, 4.0, 0.0, true)),
            ["E1", "O1", "P", "G"],
            "round the lane"
        );

        let mut core = core_on_line(&entry_pair_graph(false), Vec::new());
        assert_eq!(
            route_from_e1(&mut core, robot, input(other, 4.0, 0.0, true)),
            ["E1", "E2", "G"],
            "no way round"
        );

        let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
        hold_release(&mut core, other, task, vec!["E2".into(), "G".into()], 1);
        assert_eq!(
            route_from_e1(&mut core, robot, releasing(other, 4.0, 1, task)),
            ["E1", "E2", "G"],
            "driving through"
        );
    }

    /// A route goes with the task it was planned for: the robot that finishes
    /// it lets it go though a binding of other work is left behind, and a late
    /// copy of an earlier task's ending leaves the route of the task now out.
    #[test]
    fn a_route_ends_with_the_task_it_was_planned_for() {
        let graph = line_graph(10, None);
        let (robot, left_behind, done) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let completed = |task_id| RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id,
        };

        let mut core = core_on_line(&graph, Vec::new());
        core.task_robot.insert(left_behind, robot);
        core.take_route(robot, done, line_route(10), (0.0, 0.0));
        core.apply_robot_event(&completed(done));
        assert!(!core.routes.contains_key(&robot), "its own task ended");

        let mut core = core_on_line(&graph, Vec::new());
        core.take_route(robot, done, line_route(10), (0.0, 0.0));
        core.apply_robot_event(&completed(left_behind));
        assert_eq!(
            core.route_of(robot),
            Some(line_route(10).as_slice()),
            "a late copy"
        );
    }

    /// An idle robot at the node a held robot's release stops short of is
    /// moved to a wait node, as one standing in a zone it waits for is.
    #[test]
    fn an_idle_robot_at_the_node_a_release_stops_short_of_is_moved() {
        let mut core = push_core();
        let (waiting, idle) = (Uuid::new_v4(), Uuid::new_v4());
        core.routes
            .insert(waiting, ["A", "M", "B"].map(str::to_owned).to_vec());
        core.node_waits.insert(
            waiting,
            NodeWait {
                node: "M".to_owned(),
                holders: vec![idle],
                kind: WaitKind::Node,
            },
        );
        core.push_idle_blockers(
            &[
                input(waiting, 0.0, 0.0, false),
                input(idle, 10.0, 0.0, true),
            ],
            &HashSet::new(),
        );
        assert_eq!(
            core.wait_moves.get(&idle).map(|m| m.node.as_str()),
            Some("W1")
        );
    }

    /// A robot on its way from `A` turns north at `M` (5, 0) for `N` (5, 5);
    /// past the turn the line goes on to the wait node `B` (9, 0), and from
    /// there up to the wait node `W` (9, 6). `R` (-4, 0) lies behind `A`.
    fn field_core() -> FleetCore {
        field_core_with(false, Vec::new())
    }

    /// [`field_core`], with the wait node `C` (10, 0) past `B` on the line
    /// if `past_b`, and `zones`.
    fn field_core_with(past_b: bool, zones: Vec<Zone>) -> FleetCore {
        let wait = |id, x, y| RouteNode {
            service_point: true,
            wait_models: Vec::new(),
            ..node(id, x, y)
        };
        let mut nodes = vec![
            node("R", -4.0, 0.0),
            node("A", 0.0, 0.0),
            node("M", 5.0, 0.0),
            node("N", 5.0, 5.0),
            wait("B", 9.0, 0.0),
            wait("W", 9.0, 6.0),
        ];
        let mut links = [
            two_way("RA", "R", "A"),
            two_way("AM", "A", "M"),
            two_way("MN", "M", "N"),
            two_way("MB", "M", "B"),
            two_way("BW", "B", "W"),
        ]
        .concat();
        if past_b {
            nodes.push(wait("C", 10.0, 0.0));
            links.extend(two_way("BC", "B", "C"));
        }
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    /// The robot on its way at (3, 0), stopped on its protective field with
    /// its route on through `M` to `N`, facing back the way it came: it
    /// reverses, and its field reaches the way it drives, not the way it faces.
    fn stopped_on_its_field(core: &mut FleetCore) -> RobotInput {
        let (stopped, task) = (Uuid::new_v4(), Uuid::new_v4());
        let mut input = input(stopped, 3.0, 0.0, false);
        core.take_route(
            stopped,
            task,
            ["A", "M", "N"].map(str::to_owned).to_vec(),
            input.position,
        );
        input.reported_executing = Some(task);
        input.route_next = Some(1);
        input.theta = std::f64::consts::PI;
        input.field_violation = true;
        input
    }

    /// A robot traffic holds waiting for a robot stopped on its protective
    /// field, standing nearest it, closes a ring with it once the field has
    /// held long enough: the ring is found, and the waiting robot gives way to
    /// a wait node, as the stopped one drives on only once it has gone. Small
    /// robots 2 m apart stand farther off than the field reaches, and close
    /// none. See ADR-105.
    #[test]
    fn a_robot_waiting_inside_the_field_of_the_robot_it_waits_for_gives_way() {
        let carrier = crate::node_pairs::Footprint {
            length_m: 2.1,
            width_m: 1.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let scene = |footprint: crate::node_pairs::Footprint| {
            let mut core = field_core();
            let (mission, task) = nav_mission_to("R");
            core.submit_mission(mission).unwrap();
            let waiting = Uuid::new_v4();
            let at_m = |available| RobotInput {
                footprint: Some(footprint),
                ..input(waiting, 5.0, 0.0, available)
            };
            let d = core.begin_tick(&[at_m(true)]);
            assert!(d.dispatches.iter().any(|d| d.task_uuid == task), "{d:?}");
            core.confirm_dispatch(task, waiting);
            let mut stopped = stopped_on_its_field(&mut core);
            stopped.footprint = Some(footprint);
            let mut held = at_m(false);
            held.reported_executing = Some(task);
            held.route_next = Some(1);
            core.node_waits.insert(
                waiting,
                NodeWait {
                    node: "A".to_owned(),
                    holders: vec![stopped.robot_id],
                    kind: WaitKind::Node,
                },
            );
            core.field_stopped_since
                .insert(stopped.robot_id, core.clock.sim_time_ms());
            (core, [stopped, held], task)
        };

        let (mut core, inputs, task) = scene(carrier);
        let (stopped, waiting) = (inputs[0].robot_id, inputs[1].robot_id);
        core.find_wait_rings(&inputs);
        assert!(
            !core.same_ring(stopped, waiting),
            "before the field has held long enough"
        );
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        core.find_wait_rings(&inputs);
        assert!(core.same_ring(stopped, waiting), "{:?}", core.traffic_rings);
        let cancels = core.give_way(&inputs);
        assert_eq!(cancels.len(), 1, "{cancels:?}");
        assert_eq!(cancels[0].robot_id, waiting);
        assert!(
            matches!(cancels[0].interrupt, Interrupt::CancelTask { task_id } if task_id == task),
            "{cancels:?}"
        );

        let small = crate::node_pairs::Footprint {
            length_m: 0.4,
            width_m: 0.3,
            field_side_margin_m: 0.3,
            field_front_margin_m: 0.3,
        };
        let (mut core, inputs, _) = scene(small);
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        core.find_wait_rings(&inputs);
        assert!(core.traffic_rings.is_empty(), "past the field's reach");
    }

    /// On a curve, the strip ahead of a robot stopped on its field runs the
    /// way it drives there, along the curve, as its fields reach: not toward
    /// the node the curve ends at. A third of the way round the half circle
    /// `S`–`E`, that node lies off to the side.
    #[test]
    fn the_strip_ahead_on_a_curve_runs_along_it() {
        let half_circle =
            probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("S", 95.0, 5.0), node("E", 95.0, 9.0)],
            &[RouteLink {
                trajectory: Some(half_circle),
                ..link("SE", "S", "E")
            }],
        );
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        let round = 30_f64.to_radians();
        let at = (
            2.0_f64.mul_add(round.sin(), 95.0),
            2.0_f64.mul_add(-round.cos(), 7.0),
        );
        core.take_route(robot, task, vec!["S".to_owned(), "E".to_owned()], at);
        let mut stopped = input(robot, at.0, at.1, false);
        stopped.reported_executing = Some(task);
        stopped.route_next = Some(1);
        let strip = core.field_ahead(&stopped).expect("a strip");
        assert!(
            (strip.way.0 - round.cos()).abs() < 0.05 && (strip.way.1 - round.sin()).abs() < 0.05,
            "{strip:?}"
        );
    }

    /// An idle robot standing ahead of a robot stopped on its protective field
    /// for long enough, off its route past the turn, is moved to a wait node
    /// out of the strip ahead of it; not before.
    #[test]
    fn an_idle_robot_ahead_of_a_robot_stopped_on_its_field_is_moved_out_of_it() {
        let mut core = field_core();
        let stopped = stopped_on_its_field(&mut core);
        let idle = Uuid::new_v4();
        let robots = [stopped.clone(), input(idle, 9.0, 0.0, true)];
        core.push_idle_blockers(&robots, &HashSet::new());
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS - 1).unwrap();
        core.push_idle_blockers(&robots, &HashSet::new());
        assert!(core.wait_moves.is_empty(), "moved before its time");
        core.clock.advance(1).unwrap();
        core.push_idle_blockers(&robots, &HashSet::new());
        assert_eq!(
            core.wait_moves.get(&idle).map(|m| m.node.as_str()),
            Some("W")
        );
    }

    /// Left where they are: an idle robot behind the stopped one; one past a
    /// robot with work that stands nearer ahead, which is waited for; any
    /// robot ahead of one stopped on its field with no route, or of one whose
    /// field came clear in between and so has stood on it too short a time.
    #[test]
    fn only_the_nearest_robot_ahead_idle_is_moved_out_of_a_field() {
        let after = |robots: &[RobotInput], clear_between: bool| {
            let mut core = field_core();
            core.take_route(
                robots[0].robot_id,
                robots[0].reported_executing.expect("its task"),
                ["A", "M", "N"].map(str::to_owned).to_vec(),
                robots[0].position,
            );
            core.push_idle_blockers(robots, &HashSet::new());
            core.clock.advance(FIELD_STOP_PUSH_AFTER_MS / 2).unwrap();
            if clear_between {
                let mut clear = robots.to_vec();
                clear[0].field_violation = false;
                core.push_idle_blockers(&clear, &HashSet::new());
            }
            core.clock.advance(FIELD_STOP_PUSH_AFTER_MS / 2).unwrap();
            core.push_idle_blockers(robots, &HashSet::new());
            core.wait_moves
        };
        let stopped = stopped_on_its_field(&mut field_core());
        let (idle, other) = (Uuid::new_v4(), Uuid::new_v4());
        let behind = [stopped.clone(), input(idle, -4.0, 0.0, true)];
        assert!(after(&behind, false).is_empty(), "behind");
        let past_one_with_work = [
            stopped.clone(),
            input(other, 6.0, 0.0, false),
            input(idle, 9.0, 0.0, true),
        ];
        assert!(after(&past_one_with_work, false).is_empty(), "past work");
        let ahead = [stopped.clone(), input(idle, 9.0, 0.0, true)];
        assert!(after(&ahead, true).is_empty(), "cleared in between");
        assert_eq!(after(&ahead, false).len(), 1, "the scene itself");

        // Facing the idle robot, as only its route would turn it the other way.
        let mut no_route = ahead.clone();
        no_route[0].theta = 0.0;
        no_route[0].route_next = None;
        let mut core = field_core();
        core.push_idle_blockers(&no_route, &HashSet::new());
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        core.push_idle_blockers(&no_route, &HashSet::new());
        assert!(core.wait_moves.is_empty(), "no route");
    }

    /// A robot that has gone silent on a breached field moves nothing: its
    /// report is the last heard. Heard again, it counts its time afresh.
    #[test]
    fn a_silent_field_report_does_not_move_another_robot() {
        let mut core = field_core();
        let stopped = stopped_on_its_field(&mut core);
        let idle = Uuid::new_v4();
        let mut robots = [stopped, input(idle, 9.0, 0.0, true)];
        core.push_idle_blockers(&robots, &HashSet::new());

        robots[0].silent = true;
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        core.push_idle_blockers(&robots, &HashSet::new());
        assert!(core.wait_moves.is_empty(), "silent");

        robots[0].silent = false;
        core.push_idle_blockers(&robots, &HashSet::new());
        assert!(core.wait_moves.is_empty(), "a fresh time once heard again");
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        core.push_idle_blockers(&robots, &HashSet::new());
        assert_eq!(
            core.wait_moves.get(&idle).map(|m| m.node.as_str()),
            Some("W")
        );
    }

    /// The next node a robot reports for its previous task does not point
    /// the strip ahead along a newer route: nothing is moved until it reports
    /// the task the route is for, and the time it has stood on its field runs
    /// on across the change.
    #[test]
    fn a_previous_tasks_next_node_does_not_pick_the_field_direction() {
        let mut core = field_core();
        let mut stopped = stopped_on_its_field(&mut core);
        let old = stopped.reported_executing.expect("its task");
        core.take_route(
            stopped.robot_id,
            old,
            ["R", "A", "M", "N"].map(str::to_owned).to_vec(),
            stopped.position,
        );
        stopped.route_next = Some(2);
        let idle = Uuid::new_v4();
        let mut robots = [stopped, input(idle, 5.0, 5.0, true)];
        core.field_stopped(&robots);
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        assert!(
            core.field_stopped(&robots).is_empty(),
            "east, the way it drives, holds nobody"
        );

        let new = Uuid::new_v4();
        core.take_route(
            robots[0].robot_id,
            new,
            ["A", "M", "N"].map(str::to_owned).to_vec(),
            robots[0].position,
        );
        assert!(
            core.field_stopped(&robots).is_empty(),
            "the old task's index"
        );

        robots[0].reported_executing = Some(new);
        robots[0].route_next = Some(1);
        robots[1].position = (9.0, 0.0);
        assert_eq!(core.field_stopped(&robots).len(), 1, "the new task's");
    }

    /// An idle robot both in the zone a robot waits for and ahead of one
    /// stopped on its field goes where it clears both: not to the nearer
    /// wait node `C` out of the zone but in the strip ahead. The zone is
    /// waited for by the robot stopped on its field, or by another robot
    /// judged before it.
    #[test]
    fn a_robot_in_two_holds_goes_where_it_clears_both() {
        for same in [true, false] {
            let mut core = field_core_with(true, vec![square_zone("Z", 4.5, 9.5)]);
            let stopped = stopped_on_its_field(&mut core);
            let idle = Uuid::new_v4();
            let before = Uuid::nil();
            let robots = [
                stopped,
                input(idle, 9.0, 0.0, true),
                input(before, -4.0, 0.0, false),
            ];
            core.field_stopped(&robots);
            core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
            let in_the_zone = vec![ZoneWait {
                zone: "Z".to_owned(),
                standing: vec![idle],
                granted: Vec::new(),
            }];
            let waiting = if same { robots[0].robot_id } else { before };
            core.traffic_waits.insert(waiting, in_the_zone);
            core.push_idle_blockers(&robots, &HashSet::new());
            assert_eq!(
                core.wait_moves.get(&idle).map(|m| m.node.as_str()),
                Some("W"),
                "out of both the zone and the strip, same {same}"
            );
        }
    }

    /// A one-way link from `A` (0, 0) to `B` (10, 0), with `C` at `c` if
    /// given.
    pub(super) fn rejoin_core(c: Option<(f64, f64)>) -> FleetCore {
        let mut nodes = vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)];
        nodes.extend(c.map(|(x, y)| node("C", x, y)));
        let graph = RouteGraph::from_nodes_and_links(nodes, &[link("AB", "A", "B")]);
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new())
    }

    /// A robot at `(x, y)` facing back toward `A`, against its link: it cannot
    /// set off where it stands. It speaks `contract`.
    pub(super) fn facing_back(robot: Uuid, (x, y): (f64, f64), contract: u32) -> RobotInput {
        let mut input = handed_over(input(robot, x, y, true), contract, &[]);
        input.theta = std::f64::consts::PI;
        input
    }

    pub(super) fn tick(core: &mut FleetCore, robots: &[RobotInput]) -> TickDecision {
        let decision = core.begin_tick(robots);
        core.finish_tick();
        decision
    }

    /// A robot stranded within reach of a node, the node along its axis, is
    /// brought back onto it once its key has been on automatic long enough:
    /// a rejoin whose route is that one node. No alarm stands while it waits or
    /// drives, and the move ends on the node.
    #[test]
    fn a_robot_off_a_node_within_reach_is_brought_back_onto_it() {
        let mut core = rejoin_core(None);
        let robot = Uuid::new_v4();
        let at = facing_back(robot, (9.4, 0.0), REJOIN_CONTRACT);
        let first = tick(&mut core, std::slice::from_ref(&at));
        assert!(first.dispatches.is_empty(), "{first:?}");
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));

        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let sent = tick(&mut core, std::slice::from_ref(&at));
        let [dispatch] = sent.dispatches.as_slice() else {
            panic!("one rejoin: {sent:?}");
        };
        assert_eq!(dispatch.robot_id, robot);
        assert!(dispatch.spec.rejoin);
        assert_eq!(dispatch.spec.route, vec!["B".to_owned()]);
        assert_eq!(
            dispatch.spec.released_until,
            Some(0),
            "let go onto the node"
        );
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));

        core.confirm_dispatch(dispatch.task_uuid, robot);
        let driving = tick(&mut core, std::slice::from_ref(&at));
        assert!(driving.dispatches.is_empty(), "{driving:?}");
        assert!(
            !driving.interrupts.iter().any(|i| i.robot_id == robot),
            "traffic leaves it be: {driving:?}"
        );
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));

        core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: dispatch.task_uuid,
        });
        assert!(core.rejoin_moves.is_empty());
        assert!(!core.routes.contains_key(&robot));
        let on_b = facing_back(robot, (10.0, 0.0), REJOIN_CONTRACT);
        let after = tick(&mut core, std::slice::from_ref(&on_b));
        assert!(after.dispatches.is_empty(), "{after:?}");
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
    }

    /// Left to a person under the stranded alarm, with no rejoin: a robot that
    /// does not speak the rejoin contract, one beyond reach, one past half the
    /// way from the node to its nearest other node, one with the node too far
    /// off its axis, and one not on automatic.
    #[test]
    fn a_robot_the_fleet_does_not_bring_back_waits_under_the_alarm() {
        let cases = [
            (
                "an older contract",
                None,
                (9.4, 0.0),
                REJOIN_CONTRACT - 1,
                true,
            ),
            ("beyond reach", None, (8.8, 0.0), REJOIN_CONTRACT, true),
            (
                "past half the way",
                Some((10.0, 1.0)),
                (9.4, 0.0),
                REJOIN_CONTRACT,
                true,
            ),
            ("off its axis", None, (9.5, 0.4), REJOIN_CONTRACT, true),
            ("not on automatic", None, (9.4, 0.0), REJOIN_CONTRACT, false),
        ];
        for (case, c, at, contract, automatic) in cases {
            let mut core = rejoin_core(c);
            let robot = Uuid::new_v4();
            let mut input = facing_back(robot, at, contract);
            input.automatic = automatic;
            tick(&mut core, std::slice::from_ref(&input));
            core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
            let decision = tick(&mut core, std::slice::from_ref(&input));
            assert!(decision.dispatches.is_empty(), "{case}: {decision:?}");
            assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot), "{case}");
        }
    }

    /// A robot that drives no curve is asked a rejoin only onto a node within its
    /// departure tolerance, which it drives straight; farther off it would refuse,
    /// so it waits under the alarm. One that follows curves is asked up to the
    /// limit.
    #[test]
    fn a_robot_that_drives_no_curve_is_asked_only_a_straight_rejoin() {
        use probe_fleet_interface::{AnnouncedDrive, Kinematics};
        // Facing away from the node at B (10, 0), 0.6 m short of it.
        let off = |deg: f64| (9.4, 0.6 * deg.to_radians().tan());
        let cases = [
            ("no curve, 2 degrees off", false, off(2.0), true),
            ("no curve, 10 degrees off", false, off(10.0), false),
            ("curves, 10 degrees off", true, off(10.0), true),
        ];
        for (case, follows_curves, at, brought_back) in cases {
            let mut core = rejoin_core(None);
            let robot = Uuid::new_v4();
            let mut input = facing_back(robot, at, REJOIN_CONTRACT);
            input.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
                kinematics: Kinematics::Differential,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves,
                joins_links: false,
            });
            tick(&mut core, std::slice::from_ref(&input));
            core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
            let decision = tick(&mut core, std::slice::from_ref(&input));
            let rejoined = decision
                .dispatches
                .iter()
                .any(|d| d.robot_id == robot && d.spec.rejoin);
            assert_eq!(rejoined, brought_back, "{case}: {decision:?}");
            assert_eq!(
                alarm_on(&core, STRANDED_ON_LINK_CODE, robot),
                !brought_back,
                "{case}"
            );
        }
    }

    /// A mecanum robot is brought back onto a node square beside it, which it
    /// slides onto keeping its heading; a differential robot at the same place
    /// would need a turn, so it waits under the alarm.
    #[test]
    fn a_mecanum_robot_is_asked_a_rejoin_onto_a_node_beside_it() {
        use probe_fleet_interface::{AnnouncedDrive, Kinematics};
        for (kinematics, brought_back) in [
            (Kinematics::Mecanum, true),
            (Kinematics::Differential, false),
        ] {
            let mut core = rejoin_core(None);
            let robot = Uuid::new_v4();
            // 0.6 m beside the node at B (10, 0), facing along the link.
            let mut input = facing_back(robot, (10.0, -0.6), REJOIN_CONTRACT);
            input.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
                kinematics,
                transfer_sides_mrad: Vec::new(),
                depart_mrad: 87,
                follows_curves: true,
                joins_links: false,
            });
            tick(&mut core, std::slice::from_ref(&input));
            core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
            let decision = tick(&mut core, std::slice::from_ref(&input));
            let rejoin = decision
                .dispatches
                .iter()
                .find(|d| d.robot_id == robot && d.spec.rejoin);
            assert_eq!(
                rejoin.is_some(),
                brought_back,
                "{kinematics:?}: {decision:?}"
            );
            if let Some(rejoin) = rejoin {
                assert_eq!(rejoin.spec.route, vec!["B".to_owned()]);
            }
            assert_eq!(
                alarm_on(&core, STRANDED_ON_LINK_CODE, robot),
                !brought_back,
                "{kinematics:?}"
            );
        }
    }

    /// A rejoin is not sent onto a node another robot stands on: the robot
    /// waits under the alarm, and is brought back once the node is free.
    #[test]
    fn a_rejoin_is_not_let_onto_a_node_another_robot_stands_on() {
        let mut core = rejoin_core(None);
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut robots = [
            facing_back(robot, (9.4, 0.0), REJOIN_CONTRACT),
            handed_over(input(other, 10.0, 0.0, true), REJOIN_CONTRACT, &[]),
        ];
        tick(&mut core, &robots);
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let held = tick(&mut core, &robots);
        assert!(
            !held.dispatches.iter().any(|d| d.robot_id == robot),
            "{held:?}"
        );
        assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));

        robots[1].position = (0.0, 0.0);
        let free = tick(&mut core, &robots);
        assert!(
            free.dispatches
                .iter()
                .any(|d| d.robot_id == robot && d.spec.rejoin),
            "{free:?}"
        );
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
    }

    /// A refused or failed rejoin is not sent again: the alarm stands until a
    /// person has put the robot where it can set off, and the robot may be
    /// brought back again after that.
    #[test]
    fn a_refused_rejoin_is_left_to_a_person() {
        for refused in [true, false] {
            let mut core = rejoin_core(None);
            let robot = Uuid::new_v4();
            let at = facing_back(robot, (9.4, 0.0), REJOIN_CONTRACT);
            tick(&mut core, std::slice::from_ref(&at));
            core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
            let sent = tick(&mut core, std::slice::from_ref(&at));
            let task = sent.dispatches[0].task_uuid;
            if refused {
                core.refuse_dispatch(task, robot, probe_fleet_interface::REJOIN_NEEDS_TURN);
            } else {
                core.confirm_dispatch(task, robot);
                core.apply_robot_event(&RobotTaskEvent::TaskFailed {
                    robot_id: robot,
                    task_id: task,
                    error: "path_deviation".to_owned(),
                    attempt: 0,
                    handshake: None,
                    door: None,
                });
            }
            core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
            let again = tick(&mut core, std::slice::from_ref(&at));
            assert!(again.dispatches.is_empty(), "refused {refused}: {again:?}");
            assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
            assert!(!core.routes.contains_key(&robot));

            let on_a = facing_back(robot, (0.0, 0.0), REJOIN_CONTRACT);
            tick(&mut core, std::slice::from_ref(&on_a));
            assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
            assert!(core.rejoin_refused.is_empty(), "set off again, it may be");
        }
    }

    /// The rejoins of `decision` sent to `robot`.
    pub(super) fn rejoins_to(decision: &TickDecision, robot: Uuid) -> usize {
        decision
            .dispatches
            .iter()
            .filter(|d| d.robot_id == robot && d.spec.rejoin)
            .count()
    }

    /// A rejoin the robot did not take is not sent again onto its node once
    /// another robot stands there: it is withdrawn, and the robot waits under
    /// the alarm until the node is free.
    #[test]
    fn a_rejoin_not_taken_is_not_sent_again_onto_a_held_node() {
        let mut core = rejoin_core(None);
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let at = facing_back(robot, (9.4, 0.0), REJOIN_CONTRACT);
        tick(&mut core, std::slice::from_ref(&at));
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let sent = tick(&mut core, std::slice::from_ref(&at));
        let task = sent.dispatches[0].task_uuid;
        core.dispatch_not_taken(task, robot);
        let holder = handed_over(input(other, 10.0, 0.0, true), REJOIN_CONTRACT, &[]);
        let robots = [at, holder];
        let again = tick(&mut core, &robots);
        assert_eq!(rejoins_to(&again, robot), 0, "{again:?}");
        assert!(core.rejoin_moves.is_empty());
        let held = tick(&mut core, &robots);
        assert_eq!(rejoins_to(&held, robot), 0, "{held:?}");
        assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
    }

    /// A robot driving a move of the fleet's own by releases, the fleet holding
    /// no route for it, has the move routed again under its own id. Only a move
    /// that a whole tick leaves with no route is sent again under a new id,
    /// routed afresh: left as it was, it would stand at the end of what it was
    /// let on with no stall raised.
    #[test]
    fn a_move_driven_with_no_route_held_is_routed_or_sent_again() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let task = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task,
                node: "B".to_owned(),
                accepted: true,
                keeps_off_ends: false,
            },
        );
        let driving = RobotInput {
            reported_task: Some(task),
            reported_executing: Some(task),
            route_next: Some(1),
            released_until: Some(1),
            ..handed_over(full_fidelity(robot, 0.0), ROUTE_WINDOW_CONTRACT, &[])
        };
        let mut sent = tick(&mut core, std::slice::from_ref(&driving)).dispatches;
        sent.extend(tick(&mut core, std::slice::from_ref(&driving)).dispatches);
        assert_eq!(
            core.wait_moves[&robot].task, task,
            "routed under its own id"
        );
        assert!(core.routes.contains_key(&robot), "routed again");
        assert!(!sent.iter().any(|d| d.robot_id == robot), "{sent:?}");

        // Seen with no route on two ticks running, it is sent again.
        core.routes.remove(&robot);
        sent = tick(&mut core, std::slice::from_ref(&driving)).dispatches;
        core.routes.remove(&robot);
        sent.extend(tick(&mut core, std::slice::from_ref(&driving)).dispatches);
        sent.extend(tick(&mut core, std::slice::from_ref(&driving)).dispatches);
        let again = core.wait_moves[&robot].task;
        assert_ne!(again, task, "sent again under a new id");
        assert!(
            sent.iter()
                .any(|d| d.robot_id == robot && d.task_uuid == again),
            "{sent:?}"
        );
        assert!(core.routes.contains_key(&robot), "routed afresh");
    }

    /// A robot giving way that took its move to the wait node and came back
    /// without it, as after a restart, is sent the move again under a new id
    /// once a claim window has passed: the move does not stand taken for good,
    /// keeping back the work the robot let go. The work goes out again once
    /// the new move ends.
    #[test]
    fn a_lost_give_way_move_is_sent_again() {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let (mission, work) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let at = full_fidelity(robot, 0.0);
        tick(&mut core, std::slice::from_ref(&at));
        core.confirm_dispatch(work, robot);
        let attempt = core.find_task_mut(work).unwrap().attempt();
        core.yield_cancels.insert(
            work,
            GiveWay {
                node: "B".to_owned(),
                off: BTreeSet::new(),
            },
        );
        assert!(core.give_way_answer(
            &at,
            &RobotTaskEvent::TaskFailed {
                robot_id: robot,
                task_id: work,
                attempt,
                error: probe_fleet_interface::CANCELLED.to_owned(),
                door: None,
                handshake: None,
            }
        ));
        let aside = core.wait_moves[&robot].task;
        core.confirm_dispatch(aside, robot);
        let back = back_without(robot, aside, 0.0);
        tick(&mut core, std::slice::from_ref(&back));
        assert_eq!(core.wait_moves[&robot].task, aside, "within the window");
        core.clock.advance(2_000).unwrap();
        let mut sent = tick(&mut core, std::slice::from_ref(&back)).dispatches;
        sent.extend(tick(&mut core, std::slice::from_ref(&back)).dispatches);
        let again = core.wait_moves[&robot].task;
        assert_ne!(again, aside, "sent again under a new id");
        assert!(
            sent.iter()
                .any(|d| d.robot_id == robot && d.task_uuid == again),
            "{sent:?}"
        );
        assert!(core.held_for_giving_way(work), "held until the move ends");

        core.confirm_dispatch(again, robot);
        core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: again,
        });
        assert!(!core.held_for_giving_way(work));
        let on_b = full_fidelity(robot, 20.0);
        let resumed = tick(&mut core, std::slice::from_ref(&on_b));
        assert!(
            resumed
                .dispatches
                .iter()
                .any(|d| d.robot_id == robot && d.task_uuid == work),
            "{resumed:?}"
        );
    }

    /// A move of the fleet's own that takes the place of another, here one
    /// sent round robots in its way, gets a claim window of its own: the time
    /// the robot reported nothing of the first does not count against the
    /// second. Unreported for a whole window of its own, it is sent again.
    #[test]
    fn a_new_own_move_gets_a_claim_window_of_its_own() {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let robot = Uuid::new_v4();
        let first = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task: first,
                node: "B".to_owned(),
                accepted: true,
                keeps_off_ends: false,
            },
        );
        let back = full_fidelity(robot, 0.0);
        core.watch_lost_moves(std::slice::from_ref(&back));
        core.clock.advance(900).unwrap();
        core.watch_lost_moves(std::slice::from_ref(&back));
        core.reroute_cancels.insert(first, BTreeSet::new());
        core.apply_robot_event(&RobotTaskEvent::TaskFailed {
            robot_id: robot,
            task_id: first,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            attempt: 1,
            door: None,
            handshake: None,
        });
        let second = core.wait_moves[&robot].task;
        assert_ne!(first, second);
        core.confirm_dispatch(second, robot);
        core.clock.advance(100).unwrap();
        core.watch_lost_moves(std::slice::from_ref(&back));
        assert_eq!(
            core.wait_moves[&robot].task, second,
            "the second move was taken only 100 ms ago"
        );
        core.clock.advance(1_000).unwrap();
        core.watch_lost_moves(std::slice::from_ref(&back));
        assert_ne!(
            core.wait_moves[&robot].task, second,
            "unreported for a window of its own, it is sent again"
        );
    }

    /// A low robot back from a reboot with the fleet's work still out with it
    /// is not sent to charge while the work is out: a robot is given one drive
    /// at a time.
    #[test]
    fn a_low_robot_with_work_out_is_not_sent_to_charge() {
        let mut core = charge_core();
        let (mission, work) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        tick(
            &mut core,
            &[charge_input(robot, 0.0, 0.0, true, 1.0, vec![])],
        );
        core.confirm_dispatch(work, robot);

        let low = [charge_input(robot, 0.0, 0.0, true, 0.2, vec![])];
        let decision = tick(&mut core, &low);

        assert_eq!(dispatched_to(&decision, robot), Vec::<Uuid>::new());
        assert!(!core.charge_assignments.contains_key(&robot));
    }

    fn move_to(node: &str, accepted: bool) -> ParkMove {
        ParkMove {
            task: Uuid::new_v4(),
            node: node.to_owned(),
            accepted,
            keeps_off_ends: false,
        }
    }

    /// Gives `core` an order to move the robot with serial `AMR-7` to `B`.
    fn order_naming_a_robot(core: &mut FleetCore) {
        use probe_host_interface::{HostOrder, OrderIntent};

        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-PIN",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: Some("AMR-7".to_owned()),
            },
        ));
    }

    /// `robot`, serial `AMR-7`, at `x` and idle, or driving `task`.
    fn named_robot(robot: Uuid, x: f64, task: Option<Uuid>) -> RobotInput {
        let mut input = with_serial(full_fidelity(robot, x), "AMR-7");
        input.available = task.is_none();
        input.reported_task = task;
        input.reported_executing = task;
        input
    }

    fn dispatched_to(decision: &TickDecision, robot: Uuid) -> Vec<Uuid> {
        decision
            .dispatches
            .iter()
            .filter(|d| d.robot_id == robot)
            .map(|d| d.task_uuid)
            .collect()
    }

    /// A restart reads back the move of the fleet's own a robot had taken and
    /// the order naming that robot, which waited for the move to end. The robot
    /// comes back from a reboot holding neither, and reads idle: the order still
    /// waits while the fleet holds the move, so the two are never both out. The
    /// move is sent again once the claim window has passed, alone, and the
    /// order's work goes out once it ends.
    #[test]
    fn a_robot_back_from_a_restart_takes_no_pinned_work_over_a_move_the_fleet_holds() {
        let robot = Uuid::new_v4();
        let wait = move_to("M", true);
        let held = wait.task;
        let driving = [named_robot(robot, 0.0, Some(held))];
        let mut before = core_with_world();
        before.wait_moves.insert(robot, wait);
        order_naming_a_robot(&mut before);
        tick(&mut before, &driving);
        tick(&mut before, &driving);

        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &driving));
        let work = core.missions()[0].dag().tasks()[0].id().as_uuid();
        let back = [named_robot(robot, 0.0, None)];
        let first = tick(&mut core, &back);
        assert_eq!(dispatched_to(&first, robot), Vec::<Uuid>::new());

        core.clock.advance(2_000).unwrap();
        let sent = tick(&mut core, &back);
        let again = core.wait_moves[&robot].task;
        assert_ne!(again, held, "sent again under a new id");
        assert_eq!(dispatched_to(&sent, robot), vec![again]);

        core.confirm_dispatch(again, robot);
        core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: again,
        });
        let after = tick(&mut core, &[named_robot(robot, 10.0, None)]);
        assert_eq!(dispatched_to(&after, robot), vec![work]);
    }

    /// Whatever move of its own the fleet holds for a robot, to a park node
    /// before a swap, to a wait node or back onto the network, taken or not yet,
    /// work naming the robot waits for the move: a robot is given one drive at a
    /// time.
    #[test]
    fn work_naming_a_robot_waits_while_the_fleet_holds_a_move_of_its_own() {
        for kind in ["park", "wait", "rejoin"] {
            for accepted in [false, true] {
                let mut core = core_with_world();
                let robot = Uuid::new_v4();
                let own = move_to("M", accepted);
                let moves = match kind {
                    "park" => &mut core.park_moves,
                    "wait" => &mut core.wait_moves,
                    _ => &mut core.rejoin_moves,
                };
                moves.insert(robot, own);
                order_naming_a_robot(&mut core);
                let idle = [named_robot(robot, 0.0, None)];
                for _ in 0..3 {
                    let decision = tick(&mut core, &idle);
                    let held: Vec<Uuid> = [&core.park_moves, &core.wait_moves, &core.rejoin_moves]
                        .into_iter()
                        .filter_map(|moves| moves.get(&robot).map(|m| m.task))
                        .collect();
                    let sent = dispatched_to(&decision, robot);
                    assert!(
                        held.is_empty() || sent.iter().all(|task| held.contains(task)),
                        "{kind}, accepted {accepted}: held {held:?}, sent {sent:?}"
                    );
                }
            }
        }
    }

    /// A move of the fleet's own held for a robot that is running the fleet's
    /// work, as a ledger reached late reads one back into a running fleet, is
    /// let go: sent again it would take over the route of the work the robot
    /// drives, and the robot, busy, would refuse it for good.
    #[test]
    fn a_move_held_for_a_robot_running_work_is_let_go_and_the_work_keeps_its_route() {
        for accepted in [false, true] {
            let mut core = core_with_world();
            core.set_claim_window_ms(1_000);
            let (mission, work) = nav_mission_to("B");
            core.submit_mission(mission).unwrap();
            let robot = Uuid::new_v4();
            tick(&mut core, &[full_fidelity(robot, 0.0)]);
            core.confirm_dispatch(work, robot);
            let route = core.routes[&robot].clone();
            core.wait_moves.insert(robot, move_to("M", accepted));

            let at_work = [named_robot(robot, 0.0, Some(work))];
            for _ in 0..3 {
                let decision = tick(&mut core, &at_work);
                assert_eq!(
                    dispatched_to(&decision, robot),
                    Vec::<Uuid>::new(),
                    "accepted {accepted}"
                );
                core.clock.advance(600).unwrap();
            }
            assert!(!core.wait_moves.contains_key(&robot), "accepted {accepted}");
            assert_eq!(core.routes.get(&robot), Some(&route));
            assert_eq!(core.route_heads[&robot].task, work);
        }
    }
}
