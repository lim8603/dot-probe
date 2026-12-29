use super::keep_off::{Barred, KeepOff, off_nodes};
use super::*;
use probe_fleet_interface::{Capabilities, capability};
use probe_host_interface::{HostEndReason, HostPayloadLocation, HostRejectionReason, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Pose, RouteLink, RouteNode, Zone};

use crate::mission::{Mission, MissionSpec};
use crate::task::{Task, TaskDag};

pub(crate) fn node(id: &str, x: f64, y: f64) -> RouteNode {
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

pub(crate) fn link(id: &str, from: &str, to: &str) -> RouteLink {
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
pub(crate) fn two_way(id: &str, a: &str, b: &str) -> [RouteLink; 2] {
    [link(id, a, b), link(&format!("{id}~r"), b, a)]
}

/// How many routes `core` holds, each judged known to the world's graph or
/// not as a pass over its nodes judges it now.
pub(super) fn routes_judged(core: &FleetCore) -> usize {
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

pub(crate) fn square_zone(id: &str, x0: f64, x1: f64) -> Zone {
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

/// One equipment placement; these tests look only at `enabled`.
pub(super) fn equipment(id: &str) -> probe_world::Equipment {
    probe_world::Equipment {
        charge_models: None,
        enabled: true,
        id: id.to_string(),
        equipment_id: None,
        label: None,
        equipment_type: "conveyor".to_string(),
        pose: Pose::new(0.0, 0.0, 0.0),
        properties: serde_json::Value::Null,
    }
}

/// A line A(0)—M(10)—B(20) with one zone per node, so a hop A→M→B crosses
/// ZA → ZM → ZB.
pub(super) fn line_world() -> (RouteGraph, Vec<Zone>) {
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

pub(super) fn nav_caps() -> Capabilities {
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
        carried_off: false,
        link: crate::session::LinkMarks::default(),
        signal: None,
        tripped: false,
        battery: 1.0,
        battery_said: true,
        position: (x, y),
        localized: true,
        last_place: None,
        placing: crate::place_check::Placing::default(),
        paused: false,
        task_events: Vec::new(),
        reported_task: None,
        reported_executing: None,
        answered: None,
        route_next: None,
        drive: crate::drive_shadow::DriveNow::default(),
        release: None,
        held_route: None,
        route_answers: Vec::new(),
        speed_cap: None,
        theta: 0.0,
        run_state: RobotRunState::Idle,
        reported_mission: None,
        reported_completed: Vec::new(),
        reported_alarms: Vec::new(),
        frame_alarms: Vec::new(),
        reported_fault: RobotFaultState::None,
        reported_load: None,
        reported_slot_loads: Vec::new(),
        last_scan: None,
        doors_left_open: Vec::new(),
        system_reset_refusals: Vec::new(),
        heard: true,
        ending_for_system_reset: false,
        awaits_route: false,
        work_left: false,
        field_violation: false,
        automatic: true,
        mode_unsaid: false,
        longer_side_m: None,
        model_id: None,
        handover: HandoverInput::default(),
        footprint: None,
    }
}

pub(super) fn event_names(core: &FleetCore) -> Vec<&'static str> {
    core.event_log()
        .events()
        .iter()
        .map(ProbeEvent::type_name)
        .collect()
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

// ── Robot axis (ADR-068) ────────────────────────────────────────────────
//
// Robots are the only kind with no design layer. They reach a solution by
// **assignment**, not placement, so a robot's `enabled` is the override or
// nothing, and nothing means available.

pub(super) fn off_graph_alarm(core: &FleetCore, robot: Uuid) -> Option<&Alarm> {
    core.active_alarms()
        .find(|a| a.code.as_str() == OFF_GRAPH_CODE && a.source == robot.to_string())
}

pub(super) fn comms_lost_alarm(core: &FleetCore, robot: Uuid) -> Option<&Alarm> {
    core.active_alarms()
        .find(|a| a.code.as_str() == COMMS_LOST_CODE && a.source == robot.to_string())
}

pub(super) fn silent(robot: Uuid) -> RobotInput {
    let mut quiet = input(robot, 5.0, 0.0, false);
    quiet.silent = true;
    quiet
}

/// The timeline notes of `wanted` about `robot`, each by its params. Every one
/// must stand as no alarm.
pub(super) fn noted(core: &FleetCore, wanted: &str, robot: Uuid) -> Vec<BTreeMap<String, String>> {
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

/// The timeline notes of `wanted`, about any order, each by its params. Every one must stand
/// as no alarm.
pub(super) fn noted_of_order(core: &FleetCore, wanted: &str) -> Vec<BTreeMap<String, String>> {
    let events = core.event_log().events().iter();
    let notes = events.filter_map(|e| match e {
        ProbeEvent::AlarmRaised {
            alarm_code,
            params,
            standing,
            ..
        } if alarm_code == wanted => Some((params.clone(), *standing)),
        _ => None,
    });
    notes
        .inspect(|(_, standing)| assert!(!standing, "{wanted} stands as no alarm"))
        .map(|(params, _)| params)
        .collect()
}

/// `robot` on `boot`, its frames carrying the refusal `seq` for `reason`.
pub(super) fn refusing(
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

/// A(0)—M(10)—B(20) the short way and A—D(10, 15)—B the long way, with the
/// planner built on the graph as drawn, as a world install builds it.
pub(super) fn core_with_detour(edit: impl Fn(&mut Vec<RouteNode>)) -> FleetCore {
    core_with_detour_and_zones(edit, vec![])
}

pub(super) fn core_with_detour_and_zones(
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

pub(super) fn dispatched_route(core: &mut FleetCore, target: &str) -> serde_json::Value {
    dispatched_route_from(core, (0.0, 0.0), target)
}

pub(super) fn dispatched_route_from(
    core: &mut FleetCore,
    (x, y): (f64, f64),
    target: &str,
) -> serde_json::Value {
    dispatched_route_of(core, input(Uuid::new_v4(), x, y, true), target)
}

pub(super) fn dispatched_route_of(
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
pub(super) fn announcing_drive(robot: RobotInput, follows_curves: bool) -> RobotInput {
    use probe_fleet_interface::{AnnouncedDrive, CONTRACT_VERSION, Kinematics};
    let mut robot = handed_over(robot, CONTRACT_VERSION, &[]);
    robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
        kinematics: Kinematics::Differential,
        transfer_sides_mrad: Vec::new(),
        depart_mrad: 87,
        follows_curves,
        joins_links: false,
        stops_on_links: false,
        takes_speed_caps: true,
    });
    robot
}

/// A zone tagged `tag` around M of [`core_with_detour`], the short way.
pub(super) fn zone_around_m(tag: ZoneTaxonomy) -> Zone {
    Zone {
        polygon: Polygon::new(vec![[8.0, -2.0], [12.0, -2.0], [12.0, 2.0], [8.0, 2.0]]),
        tags: vec![tag],
        ..square_zone("Z", 0.0, 0.0)
    }
}

/// A (0, 0) → B (20, 0) along a curve that bows down to about y = −6 between
/// them, beside a straight way round through D (10, 15): the curve's chord
/// runs along y = 0, its curve does not. See ADR-096 D6.
pub(super) fn core_with_a_bowed_link(zones: Vec<Zone>) -> FleetCore {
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
pub(super) fn zone_band(id: &str, tag: ZoneTaxonomy, y0: f64, y1: f64) -> Zone {
    Zone {
        polygon: Polygon::new(vec![[8.0, y0], [12.0, y0], [12.0, y1], [8.0, y1]]),
        tags: vec![tag],
        ..square_zone(id, 0.0, 0.0)
    }
}

/// Robot 1 at `A` sent to `B` and robot 2 at `B` sent to `A` on the line
/// world, each across the middle zone `ZM`: each is given its work while the
/// other is not free to take it, as the robot already at a place would be
/// given the work there. Robot 1 is given its work first, robot 2 the tick
/// after, as robot 1 is routed into `ZM`. Returns the two robots and their
/// missions.
pub(super) fn sent_across(core: &mut FleetCore) -> ([Uuid; 2], [Uuid; 2]) {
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

/// The line world with a branch up from `M`: wait nodes `W1` (10, 10) inside
/// zone `ZW`, and `W2` (10, 20) and `W3` (20, 10) past it.
pub(super) fn push_core() -> FleetCore {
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
pub(super) fn moves_sent(decision: &TickDecision, robot: Uuid) -> Vec<String> {
    decision
        .dispatches
        .iter()
        .filter(|d| d.robot_id == robot)
        .filter_map(|d| d.spec.target.as_ref().map(|t| t.place().to_owned()))
        .collect()
}

// ── World swap by reservation (ADR-039 Amendment 4) ─────────────────────

pub(super) fn parts_of(graph: RouteGraph, zones: Vec<Zone>) -> WorldParts {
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
pub(super) fn world_without_a(from: &str) -> (RouteGraph, Vec<Zone>) {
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
        carried_off: false,
        link: crate::session::LinkMarks::default(),
        signal: None,
        tripped: false,
        battery,
        battery_said: battery.is_finite(),
        position: (x, y),
        localized: true,
        last_place: None,
        placing: crate::place_check::Placing::default(),
        paused: false,
        task_events: events,
        reported_task: None,
        reported_executing: None,
        answered: None,
        route_next: None,
        drive: crate::drive_shadow::DriveNow::default(),
        release: None,
        held_route: None,
        route_answers: Vec::new(),
        speed_cap: None,
        theta: 0.0,
        run_state: RobotRunState::Idle,
        reported_mission: None,
        reported_completed: Vec::new(),
        reported_alarms: Vec::new(),
        frame_alarms: Vec::new(),
        reported_fault: RobotFaultState::None,
        reported_load: None,
        reported_slot_loads: Vec::new(),
        last_scan: None,
        doors_left_open: Vec::new(),
        system_reset_refusals: Vec::new(),
        heard: true,
        ending_for_system_reset: false,
        awaits_route: false,
        work_left: false,
        field_violation: false,
        automatic: true,
        mode_unsaid: false,
        longer_side_m: None,
        model_id: None,
        handover: HandoverInput::default(),
        footprint: None,
    }
}

pub(super) fn dock_status(core: &FleetCore) -> ChargerStatus {
    core.charger_readouts()[0].1.status
}

/// A charger that reports itself free but whose driver rejects every
/// reservation.
pub(super) struct RefusingCharger(pub(super) StubCharger);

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

/// A [`charge_core`] with `robot` charging on its charger.
pub(super) fn charging_core(robot: Uuid) -> FleetCore {
    let mut core = charge_core();
    core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    core.charge_assignments
        .get_mut(&robot)
        .expect("a charge cycle")
        .stage = ChargeStage::Charging;
    core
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

/// Two links crossing half way along with no node there, `A0 → A1` east
/// and `B0 → B1` north, each one's nodes 10 m from the other link, with
/// carriers on them that drive by releases: `a` at `A0` to drive to `A1`,
/// let on no further yet, and `b` at `b_y` along the second, on its way to
/// `B1` and let on to it, or with `b_idle`, standing there with no route.
pub(super) fn crossing(b_y: f64, b_idle: bool) -> (FleetCore, [Uuid; 2], Vec<RobotInput>) {
    crossing_with(b_y, b_idle, Vec::new(), Vec::new())
}

/// [`crossing`] on a network with `more_nodes` and `more_links` besides.
pub(super) fn crossing_with(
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
                aside: false,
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
                route_hash: String::new(),
            },
        );
        inputs.push(RobotInput {
            reported_task: Some(task),
            reported_executing: Some(task),
            route_next: Some(1),
            release: Some(ReleaseHeld::dispatched(
                u32::try_from(until).unwrap_or(u32::MAX),
            )),
            footprint,
            drive: DriveNow {
                speed: if robot == b { 1.0 } else { 0.0 },
                ..DriveNow::default()
            },
            ..handed_over(input(robot, x, y, false), CONTRACT_VERSION, &[])
        });
    }
    (core, [a, b], inputs)
}

pub(super) fn release_grew(d: &TickDecision, robot: Uuid) -> bool {
    d.interrupts
        .iter()
        .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::Release { .. }))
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

/// [`charge_input`] for a robot fitted to charge at a charger it works over
/// its own PIO module: a charge contactor and the RF module `p-1` speaks.
pub(super) fn fitted_input(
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

// ── Order axis ──────────────────────────────────────────────────────────

pub(super) fn transport_order() -> Order {
    Order::new(
        OrderSource::OrderSimulator,
        OrderSpec::new("M", "B", "pallet"),
    )
}

// ── Held missions ────────────────────────────────────────────

/// A transport whose carrier finished the pickup leg and was sent the
/// delivery leg: `(core, host, carrier, delivery leg)`.
pub(super) fn transport_past_the_pickup() -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid)
{
    transport_past_the_pickup_in(core_with_world())
}

/// [`transport_past_the_pickup`] in `core`'s world, which has the nodes A, M and B of
/// the line.
pub(super) fn transport_past_the_pickup_in(
    mut core: FleetCore,
) -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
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
pub(super) fn report(
    core: &mut FleetCore,
    carrier: Uuid,
    events: Vec<RobotTaskEvent>,
) -> TickDecision {
    let mut reported = input(carrier, 20.0, 0.0, true);
    reported.task_events = events;
    let decision = core.begin_tick(&[reported]);
    core.finish_tick();
    decision
}

/// Whether any work is dispatched to `robot` while it stands idle beside
/// another mission.
pub(super) fn takes_new_work(core: &mut FleetCore, robot: Uuid) -> bool {
    let (other, _) = nav_mission_to("A");
    core.submit_mission(other).unwrap();
    core.begin_tick(&[input(robot, 20.0, 0.0, true)])
        .dispatches
        .iter()
        .any(|d| d.robot_id == robot)
}

/// A transport held while its carrier drove the delivery leg:
/// `(core, host, carrier, held mission id)`.
pub(crate) fn held_transport() -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
    held_transport_in(core_with_world())
}

/// [`held_transport`] in `core`'s world, as [`transport_past_the_pickup_in`].
pub(super) fn held_transport_in(
    core: FleetCore,
) -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup_in(core);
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

/// The last report `host` holds for `MES-H`: its state, why it ended and
/// where its payload is.
pub(super) fn ending_of(
    host: &crate::host_queue::QueuedHost,
) -> (
    HostOrderState,
    Option<HostEndReason>,
    Option<HostPayloadLocation>,
) {
    let report = host.status_of("MES-H").expect("a report");
    (report.state, report.end_reason, report.payload_location)
}

// ── Admission and cancellation (ADR-034) ────────────────────────────────

/// Wire an intake buffer to a core and hand it one order.
pub(super) fn with_upstream(
    core: &mut FleetCore,
    external_id: &str,
) -> crate::host_queue::QueuedHost {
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

/// A robot at `x` on the line reporting that it started and finished `task`.
pub(super) fn finished(robot: Uuid, x: f64, task: Uuid) -> RobotInput {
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

// ── Step places (ADR-034 ③ over ADR-037 steps) ─────────────────────────

/// A port on node B, labelled for people.
pub(super) fn labelled_port(id: &str, label: &str) -> probe_world::Port {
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
        senses_payload: false,
    }
}

/// The line world with `ports` on it.
pub(super) fn core_with_ports(ports: &[probe_world::Port]) -> FleetCore {
    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.set_world_with_ports(graph, zones, ports);
    core
}

/// Hand the core's upstream one order carrying `steps`, its intent a
/// transport whose own ends are fine.
pub(super) fn steps_order(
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

pub(super) fn loader(robot_id: Uuid, x: f64) -> RobotInput {
    let mut robot = input(robot_id, x, 0.0, true);
    robot.capabilities.add(capability::LOAD_HANDLING);
    robot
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
pub(super) fn equipment_port(executor: ProtocolExecutor) -> probe_world::Port {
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
pub(super) fn core_at_port(port: probe_world::Port, protocols: Vec<PinnedProtocol>) -> FleetCore {
    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.install_world(WorldContext::with_ports(graph, zones, &[port]).with_protocols(protocols));
    core
}

/// The dispatch of the `index`-th task of the first mission.
pub(super) fn task_spec(core: &FleetCore, index: usize) -> TaskSpec {
    let task = core.missions()[0].dag().tasks()[index].id().as_uuid();
    core.pending_task_spec(task).unwrap().unwrap()
}

/// A loader that also carries the RF PIO module the port's protocol asks for.
pub(super) fn rf_loader(robot_id: Uuid, x: f64) -> RobotInput {
    let mut robot = loader(robot_id, x);
    robot.capabilities.add(capability::PIO_RF);
    robot
}

// ── Job template expansion ──────────────────────────────────────────────

/// Build an input carrying a master-data serial, so an order can pin to it.
pub(super) fn with_serial(mut input: RobotInput, serial: &str) -> RobotInput {
    input.serial_number = Some(serial.to_owned());
    input
}

/// `robot`, named `R-1`, at `x` with its load sensor reading `load`.
pub(super) fn sensing(robot: Uuid, x: f64, load: Option<bool>) -> RobotInput {
    let mut input = with_serial(loader(robot, x), "R-1");
    input.reported_load = load;
    input
}

/// Runs a pick-then-drop order on a robot whose sensor reads `after_pick`
/// once the pick is done, and checks after every tick that no payload
/// mismatch stands. Returns the kinds of work sent and the order's host.
pub(super) fn run_sensed_order(after_pick: bool) -> (Vec<String>, crate::host_queue::QueuedHost) {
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

/// Each dispatch's task type and the load it starts with, in the order sent.
pub(super) fn loads_sent(sent: &[DispatchIntent]) -> Vec<(String, LoadAboard)> {
    sent.iter()
        .map(|d| (d.spec.task_type.clone(), d.spec.load.clone()))
        .collect()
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

/// A robot held at service point SL for release `rel-9`. Returns the core, the
/// robot, the hold task and the ticks' readiness signals so far.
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
    let hold = d2.signals[0].hold_ticket;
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
pub(super) fn hold_ticks(core: &mut FleetCore, robot: Uuid, n: usize) -> Vec<UpdateReadySignal> {
    let mut signals = Vec::new();
    for _ in 0..n {
        signals.extend(core.begin_tick(&[at_service_point(robot)]).signals);
        core.finish_tick();
    }
    signals
}

/// The robot's answer to the fleet's cancel of `task`.
pub(super) fn cancelled_by_robot(robot: Uuid, task: Uuid) -> RobotInput {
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

pub(super) fn cancellation_of(core: &FleetCore, external_id: &str) -> Option<CancelKind> {
    core.orders()
        .iter()
        .find(|r| r.external_id() == external_id)
        .and_then(|r| r.order().cancellation())
}

// ── Console orders: the operator's own submit path ──────────────────────

/// What a restart reads back: the unfinished rows `core` would write to the
/// ledger, through JSON text as the database stores them, shaped the way the
/// ledger restore shapes them.
pub(super) fn through_the_ledger(core: &FleetCore, inputs: &[RobotInput]) -> FleetPersistSnapshot {
    through_a_ledger_that_kept(core, inputs, |json| json)
}

/// [`through_the_ledger`] of a build that kept the JSON of its rows as `kept` has it.
pub(super) fn through_a_ledger_that_kept(
    core: &FleetCore,
    inputs: &[RobotInput],
    kept: impl Fn(String) -> String,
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
                *value = serde_json::from_str(&kept(value.to_string())).unwrap();
            }
            stored
        });
    let (mut snapshot, unreadable) = FleetPersistSnapshot::from_stored(rows);
    assert!(unreadable.is_empty(), "every row reads back");
    snapshot.fleet_state = core
        .fleet_state_rows()
        .into_iter()
        .map(|mut row| {
            row.body = serde_json::from_str(&kept(row.body.to_string())).unwrap();
            row
        })
        .collect();
    snapshot
}

// ── Traffic step timing ─────────────────────────────────────────────────

// ── Traffic after a restart (ADR-051, ADR-015) ──────────────────────────

/// A robot on the line at `x` reporting that it drives `task`.
pub(super) fn driving(robot: Uuid, x: f64, task: Uuid) -> RobotInput {
    let mut report = input(robot, x, 0.0, false);
    report.reported_task = Some(task);
    report
}

/// The x of a node on [`line_world`].
pub(super) fn x_of(node: &str) -> f64 {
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
pub(super) fn restarted_while_driving(robot: Uuid) -> (FleetCore, Uuid, Vec<String>) {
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

/// Leaves restored work as from a ledger that kept no route of it.
pub(super) fn forget_route(core: &mut FleetCore, task: Uuid) {
    core.find_task_mut(task).unwrap().record_route(Vec::new());
    core.unheard_ways.retain(|_, way| way.task != task);
}

pub(super) fn sent_to(decision: &TickDecision, robot: Uuid, kind: &Interrupt) -> bool {
    decision
        .interrupts
        .iter()
        .any(|i| i.robot_id == robot && &i.interrupt == kind)
}

/// A restored drive with no route recorded, held for want of one while its
/// robot is not localized.
pub(super) fn held_for_want_of_a_route(robot: Uuid) -> (FleetCore, Uuid, Vec<String>) {
    let (mut core, task, route) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut lost = driving(robot, 0.0, task);
    lost.localized = false;
    assert!(sent_to(&core.begin_tick(&[lost]), robot, &Interrupt::Pause));
    (core, task, route)
}

pub(super) fn tick_n(core: &mut FleetCore, n: usize, inputs: &[RobotInput]) {
    for _ in 0..n {
        core.begin_tick(inputs);
        core.finish_tick();
    }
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
pub(super) fn back_without(robot: Uuid, task: Uuid, x: f64) -> RobotInput {
    let mut back = full_fidelity(robot, x);
    back.reported_task = Some(task);
    back.reported_executing = None;
    back
}

/// Ticks up to `n` times with `inputs` and returns the tasks the fleet
/// released, stopping on the tick that releases any: the runtime hands them
/// to the sessions before the next tick, so later inputs would not carry
/// them.
pub(super) fn released_over(
    core: &mut FleetCore,
    n: usize,
    inputs: &[RobotInput],
) -> Vec<(Uuid, Uuid)> {
    for _ in 0..n {
        let released = core.begin_tick(inputs).released;
        core.finish_tick();
        if !released.is_empty() {
            return released;
        }
    }
    Vec::new()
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
        unsaid: Vec::new(),
        robot_id: robot.robot_id,
        boot_id: boot.into(),
        software_version: "1".into(),
        contract_version: CONTRACT_VERSION,
        model: "m".into(),
        capabilities: Vec::new(),
        load_types: None,
        announced_at_ms: 0,
        drive: None,
        hardware: None,
        software_features: Vec::new(),
        counters_chain_id: String::new(),
        host_id: String::new(),
        slots: Vec::new(),
    });
    robot.handover.announcement = crate::robot_handover::next_announcement();
    robot
}

// ── Exposure deadline ───────────────────────────────────────────────────

thread_local! {
    static WALL_MS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) fn fake_wall() -> u64 {
    WALL_MS.with(std::cell::Cell::get)
}

pub(super) fn set_wall(ms: u64) {
    WALL_MS.with(|w| w.set(ms));
}

// ── Finished orders leave memory ────────────────────────────────────────

// ── A failed handshake's report decides where the payload is ──────────

/// A failed handshake as the robot reports it, its cause an equipment delay.
pub(super) fn handshake_report(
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
pub(super) fn fail_handover(
    kind: &str,
    handshake: Option<&HandshakeFailure>,
) -> (FleetCore, crate::host_queue::QueuedHost) {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    fail_handover_of(vec![(Pick, "P-SRC"), (Drop, "P-DST")], kind, handshake)
}

/// [`fail_handover`] in an order of `steps`.
pub(super) fn fail_handover_of(
    steps: Vec<(probe_host_interface::HostStepKind, &str)>,
    kind: &str,
    handshake: Option<&HandshakeFailure>,
) -> (FleetCore, crate::host_queue::QueuedHost) {
    let mut core = core_with_ports(&[
        labelled_port("P-SRC", "Source"),
        labelled_port("P-DST", "Destination"),
    ]);
    let host = steps_order(&mut core, "MES-H", steps);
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

/// Has the site take the upstream's withdrawal of an order whose payload is aboard, and hold
/// the order.
pub(super) fn holds_when_withdrawn(core: &mut FleetCore) {
    core.site.on_cancel = crate::site_policy::LadenCancel::AcceptHold;
}

// ── A cancel the robot refuses until its handshake ends ──────────────

/// Drive `MES-H` with `robot` (fitted by `fit`) until its `kind` step is
/// under way, then withdraw it upstream: the mission is held, the step
/// cancelled, and the robot, refusing the cancel, still reports the step.
/// Returns the step.
pub(super) fn withdrawn_mid_step(
    core: &mut FleetCore,
    host: &crate::host_queue::QueuedHost,
    robot: Uuid,
    fit: fn(Uuid, f64) -> RobotInput,
    kind: &str,
) -> Uuid {
    holds_when_withdrawn(core);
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
pub(super) fn withdrawn_mid(kind: &str) -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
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

pub(super) fn ends(core: &mut FleetCore, robot: Uuid, events: Vec<RobotTaskEvent>) {
    let mut tick = loader(robot, 0.0);
    tick.task_events = events;
    core.begin_tick(&[tick]);
    core.finish_tick();
}

pub(super) fn step_state(core: &FleetCore, task: Uuid) -> TaskState {
    core.missions()
        .iter()
        .find_map(|m| m.dag().task(TaskId::from_uuid(task)))
        .map(Task::state)
        .expect("the step")
}

// ── A robot that does not hold still as traffic holds it (ADR-088 D5) ──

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

/// `robot` whose frame heard at `heard` carries a clock `skew` ms off.
pub(super) fn clocked(robot: Uuid, heard: i64, skew: i64) -> RobotInput {
    let mut r = handed_over(
        input(robot, 0.0, 0.0, true),
        probe_fleet_interface::CONTRACT_VERSION,
        &[],
    );
    r.handover.heard_wall_ms = Some(heard);
    r.handover.report.wall_clock_ms = Some(heard + skew);
    r
}

/// The line world with a dock off `B`: contact node `D` 1.5 m on, driven
/// into forwards and backed out of, and an equipment port there.
pub(super) fn core_at_dock() -> FleetCore {
    let mut port = labelled_port("P-DOCK", "Dock");
    port.equip_id = Some("EQ-1".to_owned());
    core_at_dock_with(port, Vec::new(), 0.0)
}

/// [`core_at_dock`] with `port` at the contact node `D`, carrying `protocols`,
/// the robot keeping `posture` (rad off the direction of travel) on the way in
/// and leaving with the heading it came in with.
pub(super) fn core_at_dock_with(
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
    core.install_world(WorldContext::with_ports(graph, zones, &[port]).with_protocols(protocols));
    core
}

const ROLL_ROBOT: Uuid = Uuid::from_u128(1);
const ANY_ROBOT: Uuid = Uuid::from_u128(2);

/// The [`payload_facts`] robot taking rolls only, serial `R-ROLL`, at `x`.
pub(super) fn roll_robot(x: f64) -> RobotInput {
    RobotInput {
        robot_id: ROLL_ROBOT,
        ..named("R-ROLL", x)
    }
}

/// The [`payload_facts`] robot taking any payload, serial `R-ANY`, at `x`.
pub(super) fn any_robot(x: f64) -> RobotInput {
    RobotInput {
        robot_id: ANY_ROBOT,
        ..named("R-ANY", x)
    }
}

/// Payload facts: `pallet` (500 kg) and `roll` declared, [`roll_robot`]
/// taking rolls only and [`any_robot`] any payload.
pub(super) fn payload_facts() -> crate::payload_fit::PayloadFacts {
    use crate::payload_fit::{Carrier, DeclaredPayload, PayloadFacts};
    let weighing = |kg| DeclaredPayload {
        weight_kg: Some(kg),
        ..DeclaredPayload::default()
    };
    PayloadFacts {
        declared: Some(BTreeMap::from([
            ("pallet".to_owned(), weighing(500.0)),
            ("roll".to_owned(), weighing(800.0)),
        ])),
        carriers: HashMap::from([
            (
                ROLL_ROBOT,
                Carrier {
                    accepts: Some(BTreeSet::from(["roll".to_owned()])),
                    max_payload_kg: Some(1500.0),
                    slots: Vec::new(),
                },
            ),
            (ANY_ROBOT, Carrier::default()),
        ]),
    }
}

/// The solution's declaration with `pallet` in it, the type `transport_order`
/// carries, and `max_exposure_secs` as its exposure limit (`None` = no limit).
pub(super) fn declare_pallet(core: &mut FleetCore, max_exposure_secs: Option<u64>) {
    use crate::payload_fit::{DeclaredPayload, PayloadFacts};
    core.set_payload_facts(PayloadFacts {
        declared: Some(BTreeMap::from([(
            "pallet".to_owned(),
            DeclaredPayload {
                max_exposure_secs,
                ..DeclaredPayload::default()
            },
        )])),
        ..PayloadFacts::default()
    });
}

/// A robot at `x` known by `serial`.
pub(super) fn named(serial: &str, x: f64) -> RobotInput {
    RobotInput {
        serial_number: Some(serial.to_owned()),
        ..input(Uuid::new_v4(), x, 0.0, true)
    }
}

/// A line A – M – B – C with a way round B by P: switched off, B → C
/// leaves the way A – M – P – C.
pub(super) fn detour_core() -> FleetCore {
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
pub(super) fn driving_to_c(core: &mut FleetCore, robot: Uuid, at: &RobotInput) -> Uuid {
    let (mission, task) = nav_mission_to("C");
    core.submit_mission(mission).unwrap();
    let decision = core.begin_tick(std::slice::from_ref(at));
    assert!(decision.dispatches.iter().any(|d| d.task_uuid == task));
    core.confirm_dispatch(task, robot);
    core.finish_tick();
    assert_eq!(core.routes[&robot], ["A", "M", "B", "C"]);
    task
}

pub(super) fn cancels(decision: &TickDecision, robot: Uuid) -> bool {
    decision
        .interrupts
        .iter()
        .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::CancelTask { .. }))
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

/// A world of a two-way link A (0, 0) – B (10, 0), a node C (4, 2) beside it
/// that both ends reach, and a goal G (20, 0) past B.
pub(super) fn beside_the_link() -> FleetCore {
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

/// `robot` as it says whether it joins links and follows curves.
pub(super) fn with_drive_said(robot: RobotInput, joins: bool, follows_curves: bool) -> RobotInput {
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

/// Ticks with `robots` as they stand, taking every dispatch and reporting
/// it done on the next tick, until a tick sends nothing. Returns what was
/// sent, in order.
pub(super) fn run_dispatches(core: &mut FleetCore, robots: &[RobotInput]) -> Vec<DispatchIntent> {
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
pub(super) fn pinned_steps_order(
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
pub(super) fn laden_core(robot: Uuid) -> (FleetCore, crate::host_queue::QueuedHost) {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_with_world();
    let host = steps_order(&mut core, "MES-PICK", vec![(Pick, "M")]);
    let sent = run_dispatches(&mut core, &[with_serial(loader(robot, 0.0), "R-1")]);
    assert!(sent.iter().any(|d| d.spec.task_type == "pick"), "{sent:?}");
    (core, host)
}

// ── Held-order alarms ──────────────────────────────────────────────────────

pub(super) fn order_alarm_on<'a>(
    core: &'a FleetCore,
    alarm: &str,
    mission: Uuid,
) -> Option<&'a Alarm> {
    let order = core
        .order_of_mission(mission)
        .expect("an order")
        .to_string();
    core.active_alarms()
        .find(|a| a.code.as_str() == alarm && a.source == order)
}

pub(super) fn cleared(core: &FleetCore, alarm: &str) -> bool {
    core.event_log()
        .events()
        .iter()
        .any(|e| matches!(e, ProbeEvent::AlarmCleared { alarm_code, .. } if alarm_code == alarm))
}

/// A door's protocol: its middle stage drives through the door.
pub(super) fn door_protocol(id: &str, medium: &str) -> PinnedProtocol {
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
pub(super) fn door_port(id: &str, node: &str) -> probe_world::Port {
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
pub(super) fn door_graph() -> RouteGraph {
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

pub(super) fn reach(door_pios: &[&'static str]) -> Reach {
    Reach {
        door_pios: door_pios.to_vec(),
        ..Reach::any()
    }
}

pub(super) fn route_nodes(world: &WorldContext, reach: &Reach) -> Vec<String> {
    world.route_for("A", "B", reach).unwrap().node_ids
}

/// A core on `graph` carrying door `DOOR-1`, with one navigate mission to B
/// sent to a robot that passes the door; the robot and the task.
pub(super) fn door_core_sent_to_b(graph: RouteGraph) -> (FleetCore, RobotInput, Uuid) {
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
    robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;
    robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
    let tick = core.begin_tick(std::slice::from_ref(&robot));
    assert!(tick.dispatches.iter().any(|d| d.task_uuid == task));
    core.confirm_dispatch(task, robot.robot_id);
    core.finish_tick();
    (core, robot, task)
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

pub(super) fn line_route(n: u32) -> Vec<String> {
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
pub(super) fn releasing(robot: Uuid, x: f64, next: usize, task: Uuid) -> RobotInput {
    let mut robot = handed_over(input(robot, x, 0.0, false), CONTRACT_VERSION, &[]);
    robot.route_next = Some(next);
    robot.reported_executing = Some(task);
    robot
}

/// Gives `robot` the line route for `task`, released up to `until`.
pub(super) fn hold_release(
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
            route_hash: String::new(),
        },
    );
}

/// The releases sent to `robot`, as (number, index).
pub(super) fn released(verdicts: &[InterruptIntent], robot: Uuid) -> Vec<(u32, u32)> {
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

/// A line `N0` – `N12` of links driven both ways, one metre apart, and `S`
/// below `N12` with a one-way link onto it.
pub(super) fn lane_graph() -> RouteGraph {
    lane_graph_with(Vec::new(), Vec::new())
}

/// [`lane_graph`] with a second lane that ends at `N12`, from `K0` (12, 9).
pub(super) fn lanes_that_meet() -> RouteGraph {
    let nodes = [("K0", 9.0), ("K1", 6.0), ("K2", 3.0)];
    let nodes = nodes.map(|(id, y)| node(id, 12.0, y)).to_vec();
    let links = [("K0", "K1"), ("K1", "K2"), ("K2", "N12")];
    let links = links.map(|(from, to)| two_way(from, from, to));
    lane_graph_with(nodes, links.concat())
}

/// [`lane_graph`] with `more_nodes` and `more_links`.
fn lane_graph_with(more_nodes: Vec<RouteNode>, more_links: Vec<RouteLink>) -> RouteGraph {
    let mut nodes: Vec<RouteNode> = (0..13)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.push(node("S", 12.0, -1.0));
    let mut links: Vec<RouteLink> = (1..13)
        .flat_map(|i| two_way(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("LS", "S", "N12"));
    nodes.extend(more_nodes);
    links.extend(more_links);
    RouteGraph::from_nodes_and_links(nodes, &links)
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

/// `nodes`, as a way keeps off them.
pub(super) fn off_at(nodes: &[&str]) -> KeepOff {
    off_nodes(nodes.iter().map(|node| (*node).to_owned()))
}

/// The link from `from` to `to`, as a way keeps off it.
pub(super) fn off_link(from: &str, to: &str) -> Barred {
    Barred::Link((from.to_owned(), to.to_owned()))
}

/// What `off` names, in its order: a node by its id, a link by those of its ends.
pub(super) fn named_off<'a>(off: impl IntoIterator<Item = &'a Barred>) -> Vec<String> {
    let name = |barred: &Barred| match barred {
        Barred::Node(node) => node.clone(),
        Barred::Link((from, to)) => format!("{from}-{to}"),
    };
    off.into_iter().map(name).collect()
}

pub(super) fn tick(core: &mut FleetCore, robots: &[RobotInput]) -> TickDecision {
    let decision = core.begin_tick(robots);
    core.finish_tick();
    decision
}

/// The rejoins of `decision` sent to `robot`.
pub(super) fn rejoins_to(decision: &TickDecision, robot: Uuid) -> usize {
    decision
        .dispatches
        .iter()
        .filter(|d| d.robot_id == robot && d.spec.rejoin)
        .count()
}

pub(super) fn move_to(node: &str, accepted: bool) -> ParkMove {
    ParkMove {
        task: Uuid::new_v4(),
        node: node.to_owned(),
        accepted,
        keeps_off_ends: false,
        aside: false,
    }
}

/// Gives `core` an order to move the robot with serial `AMR-7` to `B`.
pub(super) fn order_naming_a_robot(core: &mut FleetCore) {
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
pub(super) fn named_robot(robot: Uuid, x: f64, task: Option<Uuid>) -> RobotInput {
    let mut input = with_serial(full_fidelity(robot, x), "AMR-7");
    input.available = task.is_none();
    input.reported_task = task;
    input.reported_executing = task;
    input
}

pub(super) fn dispatched_to(decision: &TickDecision, robot: Uuid) -> Vec<Uuid> {
    decision
        .dispatches
        .iter()
        .filter(|d| d.robot_id == robot)
        .map(|d| d.task_uuid)
        .collect()
}
