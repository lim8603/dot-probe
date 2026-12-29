use super::super::charging::failed_charge_reason;
use super::super::tests::{
    RefusingCharger, announcing, carrier, charge_core, charge_input, charging_core,
    core_at_dock_with, core_at_port, core_on_line, core_with_world, crossing, dispatched_to,
    dock_status, en_route_to_dock, ending_of, equipment, equipment_port, event_names, fitted_input,
    handed_over, held_transport, holds_when_withdrawn, input, late_reporting, line_world,
    nav_mission_to, node, on_boot, order_state, pinned, refusal, report, sent_to, square_zone,
    standing, stop_sent, task_mismatch, through_the_ledger, tick, transport_order,
    transport_past_the_pickup, two_way, wait_core, with_serial, with_upstream, work_wait_core,
};
use super::super::tests::{
    alarm_on, cancelled_by_robot, driving, held_for_update, restarted_while_driving,
    takes_new_work, x_of,
};
use super::super::{
    AlarmGrade, BTreeMap, CAPABILITY_MISSING_CODE, CHARGE_FAILED_CODE,
    CHARGE_FAILED_RETRY_FIRST_MS, CHARGE_HELD_UNFIT_CODE, CHARGE_NOT_RISING, CHARGE_NOT_RISING_MS,
    CHARGE_RETRY_FIRST_MS, CHARGE_SOC_JUMP_CODE, CHARGE_STOPPED_CODE, CHARGE_TRIP_LATE_CODE,
    CHARGE_WAITING_AFTER_MS, CHARGE_WAITING_CODE, ChargeDone, ChargeStage, ChargerId,
    DEFAULT_TICK_DT_MS, DISPATCH_REFUSED_CODE, DRAIN_READ_AFTER_MS, ENDED_TASK_GRACE_MS, FleetCore,
    FleetPersistSnapshot, HANDSHAKE_STOP_MARGIN_MS, HandshakeCause, HandshakeFailure, HashSet,
    HeldOnStop, HostOrderState, Interrupt, InterruptIntent, LONG_WAIT_AFTER_MS, MissionId,
    MissionState, NAVIGATE, OrderState, Overrides, PORT_PROTOCOL_MISSING_CODE,
    PULLED_OFF_CHARGER_CODE, ParkMove, PinnedProtocol, ProbeEvent, ProtocolExecutor,
    ROUTE_UNAVAILABLE_CODE, Reach, RejectionReason, ReportedAlarm, RobotInput, RouteGraph,
    SHADOW_HEAD_ON_CODE, SOC_FELL_CODE, SOC_UNKNOWN_AFTER_MS, SOC_UNKNOWN_CODE, STOP_WAITING_CODE,
    Settlement, SitePolicy, TRIP_CHECK_MS, TRIP_SLACK, TRIP_STALL_MS, TRIP_SWITCH_GAIN_S,
    TRIP_SWITCH_SHARE, TaskBinding, TaskSpec, Uuid, WaitTier, WireAlarmGrade, WireAlarmRecovery,
    WorkDone, WorldContext, WorldParts, ZoneTaxonomy, congestion, node_constraint, restart_state,
};
use super::super::{
    BTreeSet, CHARGE_HELD_LADEN_CODE, CONTRACT_VERSION, PAYLOAD_MISMATCH_CODE,
    SW_UPDATE_FAILED_CODE, TaskState, UpdateOutcome, order_alarm,
};
use crate::mission::{Mission, MissionSpec};
use crate::place_check::PlaceMotion;
use crate::task::{Task, TaskDag};
use probe_charger::{ChargerStatus, StubCharger};
use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;
use probe_fleet_interface::equipment::TransferPhase;
use probe_host_interface::{
    HostEndReason, HostPayloadLocation, HostRejectionReason, HostSystem, HostWithdrawal,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, RouteNode, Zone};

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

/// A robot switched off drops out of the dispatch candidates.
#[test]
fn a_robot_the_site_switched_off_is_not_given_new_work() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let reported = input(robot, 0.0, 0.0, true);
    let id = robot.to_string();

    core.set_overrides(Overrides::from_wire([("robot", id.as_str(), false)]));
    let decision = core.begin_tick(std::slice::from_ref(&reported));
    assert!(
        decision.dispatches.is_empty(),
        "the site took this robot out of service"
    );

    // Switched back on, the same work goes out — it waited, it was not dropped.
    core.set_overrides(Overrides::from_wire([("robot", id.as_str(), true)]));
    let decision = core.begin_tick(std::slice::from_ref(&reported));
    assert_eq!(
        decision.dispatches.len(),
        1,
        "it waited, it was not dropped"
    );
}

/// The same id in another kind does not switch a robot off: the kinds are
/// namespaces of their own.
#[test]
fn switching_off_a_node_does_not_switch_off_a_robot_of_the_same_id() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let reported = input(robot, 0.0, 0.0, true);
    let id = robot.to_string();

    core.set_overrides(Overrides::from_wire([("node", id.as_str(), false)]));
    let decision = core.begin_tick(std::slice::from_ref(&reported));
    assert_eq!(decision.dispatches.len(), 1, "a node is not a robot");
}

/// A robot that connected without a serial is switched off like any other: the
/// override names its id.
#[test]
fn a_robot_with_no_serial_is_switched_off_by_its_id() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();

    let id = robot.to_string();
    core.set_overrides(Overrides::from_wire([("robot", id.as_str(), false)]));
    let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert!(decision.dispatches.is_empty(), "{decision:?}");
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

/// A charge its robot refuses, as one that stands in a dock where a payload may hang, stays
/// the same task and waits longer before each offer, whether the robot has yet to drive to
/// the charger or stands at it.
#[test]
fn a_charge_a_robot_refuses_is_offered_again_after_a_growing_wait() {
    for (x, kind) in [(0.0, "navigate"), (20.0, "charge")] {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let low = charge_input(robot, x, 0.0, true, 0.2, vec![]);
        let mut sent: Vec<(u64, Uuid)> = Vec::new();
        for tick in 0..(40_000 / DEFAULT_TICK_DT_MS) {
            let decision = core.begin_tick(std::slice::from_ref(&low));
            for dispatch in decision.dispatches {
                assert_eq!(dispatch.spec.task_type, kind);
                sent.push((tick * DEFAULT_TICK_DT_MS, dispatch.task_uuid));
                core.refuse_dispatch(dispatch.task_uuid, robot, "the payload may hang");
            }
            core.finish_tick();
        }
        assert!((3..=8).contains(&sent.len()), "{kind}: {sent:?}");
        assert!(sent.iter().all(|(_, task)| *task == sent[0].1), "{sent:?}");
        let gaps: Vec<u64> = sent.windows(2).map(|w| w[1].0 - w[0].0).collect();
        assert!(gaps.windows(2).all(|w| w[1] > w[0]), "{kind}: {gaps:?}");
        assert!(alarm_on(&core, DISPATCH_REFUSED_CODE, robot));
    }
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

/// However many chargers stand nearer with no route to them, the robot is sent
/// to the one a route reaches.
#[test]
fn a_robot_passes_over_the_near_chargers_no_route_reaches() {
    let cut_off: Vec<(String, f64)> = (0..=super::CHARGERS_ROUTED)
        .zip([2.0, 4.0, 6.0, 8.0, 10.0])
        .map(|(i, y)| (format!("X{i}"), y))
        .collect();
    assert!(cut_off.len() > super::CHARGERS_ROUTED);
    let mut nodes = vec![node("A", 0.0, 0.0), node("B", 40.0, 0.0)];
    nodes.extend(cut_off.iter().map(|(id, y)| node(id, 0.0, *y)));
    let graph = RouteGraph::from_nodes_and_links(nodes, &two_way("AB", "A", "B"));
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
    .with_energy_policy(0.3, 0.9);
    for (id, y) in &cut_off {
        core = core.with_charger(Box::new(StubCharger::new(id.as_str(), (0.0, *y), 7_000.0)));
    }
    let mut core = core.with_charger(Box::new(StubCharger::new("dock", (40.0, 0.0), 7_000.0)));
    let robot = Uuid::new_v4();

    let d = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);

    let to = d
        .dispatches
        .iter()
        .find(|i| i.robot_id == robot)
        .and_then(|i| i.spec.target.as_ref().map(TaskBinding::place));
    assert_eq!(to, Some("B"), "{:?}", d.dispatches);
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

/// A robot that never said its charge takes no new work until it says it: the
/// fleet could not send it to charge, and it would run flat on the road. On a
/// site with no charger it works on.
#[test]
fn a_robot_that_never_said_its_charge_takes_no_new_work_until_it_does() {
    let robot = Uuid::new_v4();
    let says = |battery: f64| [charge_input(robot, 0.0, 0.0, true, battery, vec![])];
    let mut core = charge_core();
    let (mission, _) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let d = core.begin_tick(&says(f64::NAN));
    core.finish_tick();
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    let d = core.begin_tick(&says(0.85));
    assert_eq!(d.dispatches.len(), 1, "said: {:?}", d.dispatches);

    let (graph, zones) = line_world();
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones);
    let (mission, _) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let d = core.begin_tick(&says(f64::NAN));
    assert_eq!(d.dispatches.len(), 1, "no charger: {:?}", d.dispatches);
}

/// A robot that stops saying its charge is judged by the last it said for
/// [`SOC_UNKNOWN_AFTER_MS`], so a report or two without it costs no work; past
/// that it takes no new work until it says it again.
#[test]
fn a_robot_that_stops_saying_its_charge_takes_no_new_work_after_a_while() {
    let long = usize::try_from(SOC_UNKNOWN_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    for (unsaid_ticks, works) in [(3, true), (long, false)] {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let said = [charge_input(robot, 0.0, 0.0, true, 0.85, vec![])];
        let mut unsaid = said.clone();
        unsaid[0].battery_said = false;
        core.begin_tick(&said);
        core.finish_tick();
        for _ in 0..unsaid_ticks {
            core.begin_tick(&unsaid);
            core.finish_tick();
        }
        let (mission, _) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(&unsaid);
        core.finish_tick();
        assert_eq!(!d.dispatches.is_empty(), works, "{:?}", d.dispatches);
        if !works {
            let d = core.begin_tick(&said);
            assert_eq!(d.dispatches.len(), 1, "said again: {:?}", d.dispatches);
        }
    }
}

/// The time a robot was not heard counts too: back after longer than
/// [`SOC_UNKNOWN_AFTER_MS`] and still not saying its charge, it is not judged by
/// the one it said before.
#[test]
fn a_robot_back_from_a_silence_is_not_judged_by_its_old_charge() {
    let long = usize::try_from(SOC_UNKNOWN_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    let robot = Uuid::new_v4();
    let mut core = charge_core();
    let said = [charge_input(robot, 0.0, 0.0, true, 0.85, vec![])];
    core.begin_tick(&said);
    core.finish_tick();
    let mut silent = said.clone();
    silent[0].silent = true;
    silent[0].available = false;
    for _ in 0..long {
        core.begin_tick(&silent);
        core.finish_tick();
    }
    let mut back = said.clone();
    back[0].battery_said = false;
    let (mission, _) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    for _ in 0..2 {
        let d = core.begin_tick(&back);
        core.finish_tick();
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    }
    assert!(standing(&core, SOC_UNKNOWN_CODE, robot).is_some());
    let d = core.begin_tick(&said);
    assert_eq!(d.dispatches.len(), 1, "said again: {:?}", d.dispatches);
}

/// A robot whose sensor reads a payload the fleet does not know of is not sent to
/// charge with it: a person settles what it carries, and is told as well that it
/// runs low. The charger goes to a robot that carries nothing.
#[test]
fn a_robot_that_reads_loaded_is_not_sent_to_charge() {
    let (loaded, empty) = (Uuid::new_v4(), Uuid::new_v4());
    let mut core = charge_core();
    let reads = |robot, x, load| RobotInput {
        reported_load: Some(load),
        ..charge_input(robot, x, 0.0, true, 0.2, vec![])
    };
    for _ in 0..3 {
        core.begin_tick(&[reads(loaded, 10.0, true)]);
        core.finish_tick();
        assert!(!core.charge_assignments.contains_key(&loaded));
    }
    assert!(standing(&core, PAYLOAD_MISMATCH_CODE, loaded).is_some());
    assert!(standing(&core, CHARGE_HELD_LADEN_CODE, loaded).is_some());

    core.begin_tick(&[reads(loaded, 10.0, true), reads(empty, 0.0, false)]);
    core.finish_tick();
    assert!(core.charge_assignments.contains_key(&empty));

    let mut core = charge_core();
    core.begin_tick(&[reads(loaded, 10.0, false)]);
    core.finish_tick();
    assert!(core.charge_assignments.contains_key(&loaded), "taken off");
    assert!(standing(&core, CHARGE_HELD_LADEN_CODE, loaded).is_none());
}

/// An order that names its robot waits like any other while the fleet does not
/// know the robot's charge, or knows it to be low: naming it does not charge it.
#[test]
fn an_order_naming_a_robot_waits_for_its_charge_too() {
    use probe_host_interface::{HostOrder, HostSystem};
    for soc in [f64::NAN, 0.2] {
        let (robot, on_the_charger) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = charge_core();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::moving("NAMED", "M").pinned_to(Some("AMR-1".to_owned())));
        let tick = |core: &mut FleetCore, soc: f64| {
            let named = RobotInput {
                serial_number: Some("AMR-1".to_owned()),
                ..charge_input(robot, 0.0, 0.0, true, soc, vec![])
            };
            let taken = charge_input(on_the_charger, 20.0, 0.0, false, 0.8, vec![]);
            let d = core.begin_tick(&[named, taken]);
            core.finish_tick();
            d.dispatches
                .into_iter()
                .filter(|i| i.robot_id == robot)
                .count()
        };
        for _ in 0..3 {
            assert_eq!(tick(&mut core, soc), 0, "{soc}");
        }
        assert_eq!(tick(&mut core, 0.85), 1, "{soc}");
    }
}

/// `robot`'s latest report, after `count` that said its charge; `said` whether this
/// one does.
fn charge_report(robot: Uuid, count: u64, said: bool) -> RobotInput {
    let mut input = charge_input(robot, 0.0, 0.0, true, 0.85, vec![]);
    input.battery_said = said;
    input.handover.heard_wall_ms = Some(1_000);
    input.handover.charge_said_count = count;
    input
}

/// Runs `core` for `ms`, reading `input` each tick.
fn run_for(core: &mut FleetCore, ms: u64, input: &RobotInput) {
    for _ in 0..ms / DEFAULT_TICK_DT_MS {
        core.begin_tick(std::slice::from_ref(input));
        core.finish_tick();
    }
}

/// The fleet reads a robot's last report every tick until it judges it silent.
/// The charge in it is as old as the report, not as the last look at it.
#[test]
fn a_report_read_again_does_not_make_its_charge_newer() {
    let robot = Uuid::new_v4();
    let mut core = charge_core();
    let last = charge_report(robot, 1, true);
    run_for(&mut core, 10_000, &last);
    let silent = RobotInput {
        silent: true,
        available: false,
        ..last
    };
    run_for(&mut core, SOC_UNKNOWN_AFTER_MS - 5_000, &silent);
    let (mission, _) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let d = core.begin_tick(&[charge_report(robot, 1, false)]);
    core.finish_tick();
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    let d = core.begin_tick(&[charge_report(robot, 2, true)]);
    assert_eq!(d.dispatches.len(), 1, "a new report: {:?}", d.dispatches);
}

/// Two reports can come in between two ticks, and the wall clock can give two
/// reports one time. A charge said in any of them counts from when it came.
#[test]
fn a_charge_said_between_two_ticks_counts_though_the_latest_report_lacks_it() {
    let robot = Uuid::new_v4();
    let mut core = charge_core();
    run_for(&mut core, 1_000, &charge_report(robot, 1, true));
    let long = SOC_UNKNOWN_AFTER_MS + 1_000;
    run_for(&mut core, long, &charge_report(robot, 1, false));
    assert!(standing(&core, SOC_UNKNOWN_CODE, robot).is_some());
    run_for(&mut core, 1_000, &charge_report(robot, 2, false));
    assert!(standing(&core, SOC_UNKNOWN_CODE, robot).is_none());
    let (mission, _) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let d = core.begin_tick(&[charge_report(robot, 2, false)]);
    assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
}

/// An order naming a robot that waits for its charge is not work the robot is on:
/// the wait for a charger raises its alarm.
#[test]
fn an_order_that_waits_for_its_robot_does_not_hide_its_wait_for_a_charger() {
    use probe_host_interface::{HostOrder, HostSystem};
    let (robot, on_the_charger) = (Uuid::new_v4(), Uuid::new_v4());
    let mut core = charge_core();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::moving("NAMED", "M").pinned_to(Some("AMR-1".to_owned())));
    let named = |soc: f64| RobotInput {
        serial_number: Some("AMR-1".to_owned()),
        ..charge_input(robot, 0.0, 0.0, true, soc, vec![])
    };
    let taken = charge_input(on_the_charger, 20.0, 0.0, false, 0.8, vec![]);
    let ticks = usize::try_from(CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    for _ in 0..ticks {
        core.begin_tick(&[named(0.2), taken.clone()]);
        core.finish_tick();
    }
    assert!(standing(&core, CHARGE_WAITING_CODE, robot).is_some());
    assert!(core.waiting_on_charge(&[named(0.2)]).contains(&robot));

    let d = core.begin_tick(&[named(0.85), taken.clone()]);
    core.confirm_dispatch(d.dispatches[0].task_uuid, robot);
    core.finish_tick();
    assert!(
        core.waiting_on_charge(&[named(0.2)]).is_empty(),
        "low again, it is on its work now"
    );
}

/// A robot charging without saying its charge is not let go for work: once off
/// the charger it would take none.
#[test]
fn a_charge_nobody_can_see_is_not_ended_for_work() {
    let long = usize::try_from(SOC_UNKNOWN_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    for (said, ticks) in [(true, 2), (false, 2), (false, long)] {
        let robot = Uuid::new_v4();
        let mut core = charging_core(robot);
        let mut at_85 = charge_input(robot, 20.0, 0.0, false, 0.85, vec![]);
        at_85.battery_said = said;
        for _ in 0..ticks {
            core.begin_tick(std::slice::from_ref(&at_85));
            core.finish_tick();
        }
        let (mission, _) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        for _ in 0..2 {
            core.begin_tick(std::slice::from_ref(&at_85));
            core.finish_tick();
        }
        let let_go = core
            .charge_assignments
            .get(&robot)
            .is_none_or(|cycle| cycle.for_work);
        assert_eq!(let_go, said, "{said} {ticks}");
    }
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

/// A robot is not let go at a charge that would send it straight back to
/// charge, however low the site sets the floor; and none is for work whose
/// dispatch another robot has yet to answer.
#[test]
fn a_charging_robot_is_let_go_only_for_work_it_would_take() {
    let let_go = |soc: f64, awaited: bool| {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.set_charge_policy(&probe_fleet_interface::policy::Charge {
            release_for_work_soc: 0.3,
            ..probe_fleet_interface::policy::Charge::default()
        });
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::Charging;
        let (mission, tasks) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        if awaited {
            core.set_awaited_answers([(tasks, Uuid::new_v4())].into());
        }
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, soc, vec![])]);
        core.charge_assignments[&robot].stage == ChargeStage::Releasing
    };
    assert!(let_go(0.35, false));
    assert!(!let_go(0.3, false), "it would go back to charge");
    assert!(!let_go(0.35, true), "another robot may have the work");
}

/// Work sent to a robot yet to answer is not offered on: the free robot goes to
/// the work behind it, and the charging one charges on.
#[test]
fn work_awaiting_its_robots_answer_takes_no_other_robot() {
    let (answering, free, charging) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let mut core = charge_core();
    core.set_charge_policy(&probe_fleet_interface::policy::Charge {
        release_for_work_soc: 0.5,
        ..probe_fleet_interface::policy::Charge::default()
    });
    core.begin_tick(&[charge_input(charging, 0.0, 0.0, true, 0.2, vec![])]);
    core.charge_assignments
        .get_mut(&charging)
        .expect("a charge cycle")
        .stage = ChargeStage::Charging;
    let (first, sent) = nav_mission_to("M");
    let (second, behind) = nav_mission_to("M");
    core.submit_mission(first).unwrap();
    core.submit_mission(second).unwrap();
    core.set_awaited_answers([(sent, answering)].into());
    let decision = core.begin_tick(&[
        charge_input(answering, 0.0, 0.0, false, 0.9, vec![]),
        charge_input(free, 0.0, 0.0, true, 0.9, vec![]),
        charge_input(charging, 20.0, 0.0, false, 0.7, vec![]),
    ]);
    let given: Vec<(Uuid, Uuid)> = decision
        .dispatches
        .iter()
        .map(|d| (d.task_uuid, d.robot_id))
        .collect();
    assert_eq!(given, [(behind, free)]);
    assert_eq!(
        core.charge_assignments[&charging].stage,
        ChargeStage::Charging
    );
}

/// Where the site asks, an urgent order no other robot can take lets a charging
/// robot go at a lower charge than other work does, down to its own floor. One
/// that only waiting made urgent goes by the floor of any work.
#[test]
fn an_urgent_order_lets_a_charging_robot_go_earlier() {
    use crate::order::OrderPriority::{self, High, Normal, Urgent};
    use crate::order::PrioritySetBy::{self, Order, Person, Waiting};
    use probe_fleet_interface::policy::{Charge, UrgentRelease};
    use probe_host_interface::{HostOrder, HostSystem};

    let let_go = |release: UrgentRelease, order: OrderPriority, by: PrioritySetBy, soc: f64| {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.set_charge_policy(&Charge {
            release_for_urgent: release,
            ..Charge::default()
        });
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.charge_assignments
            .get_mut(&robot)
            .expect("a charge cycle")
            .stage = ChargeStage::Charging;
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::moving("O", "M").with_priority(order));
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.31, vec![])]);
        let id = core.orders()[0].order().id();
        let now = core.clock_reading();
        core.orders.set_priority(id, order, by, now).unwrap();
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, soc, vec![])]);
        core.charge_assignments[&robot].stage == ChargeStage::Releasing
    };
    assert!(!let_go(UrgentRelease::Off, Urgent, Order, 0.6), "off");
    assert!(let_go(UrgentRelease::Urgent, Urgent, Order, 0.6));
    assert!(let_go(UrgentRelease::Urgent, Urgent, Person, 0.6));
    assert!(!let_go(UrgentRelease::Urgent, Urgent, Order, 0.45), "floor");
    assert!(!let_go(UrgentRelease::Urgent, High, Order, 0.6), "level");
    assert!(let_go(UrgentRelease::High, High, Order, 0.6));
    assert!(!let_go(UrgentRelease::High, Normal, Order, 0.6), "normal");
    assert!(
        !let_go(UrgentRelease::Urgent, Urgent, Waiting, 0.6),
        "raised by waiting"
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
                aside: false,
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

/// A charge last heard near its target ends too when its robot stops saying its
/// charge: above the level where a rise is judged, nothing else would end it. One
/// that still says it is left to its slow top.
#[test]
fn a_charge_nobody_can_see_rise_does_not_hold_the_charger_for_good() {
    let ticks = usize::try_from(CHARGE_NOT_RISING_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    for said in [true, false] {
        let robot = Uuid::new_v4();
        let mut core = charging_core(robot);
        core.charge_assignments
            .get_mut(&robot)
            .expect("charging")
            .target_soc = 0.98;
        let mut at_96 = charge_input(robot, 20.0, 0.0, false, 0.96, vec![]);
        at_96.battery_said = said;
        for _ in 0..ticks {
            core.begin_tick(std::slice::from_ref(&at_96));
            core.finish_tick();
        }
        assert_eq!(core.failed_charges.contains_key(&robot), !said, "{said}");
    }
}

/// A charge long at its slow top is not ended for a while without the robot saying its
/// charge: only once it has gone unsaid for [`CHARGE_NOT_RISING_MS`].
#[test]
fn a_charge_at_its_slow_top_is_ended_only_once_long_unsaid() {
    let robot = Uuid::new_v4();
    let mut core = charging_core(robot);
    core.charge_assignments
        .get_mut(&robot)
        .expect("charging")
        .target_soc = 0.98;
    let at_96 = |count, said| RobotInput {
        position: (20.0, 0.0),
        available: false,
        battery: 0.96,
        ..charge_report(robot, count, said)
    };
    let failed = |core: &FleetCore| core.failed_charges.contains_key(&robot);
    run_for(&mut core, 1_000, &at_96(1, true));
    core.clock.advance(CHARGE_NOT_RISING_MS).unwrap();
    run_for(&mut core, 1_000, &at_96(2, true));
    assert!(!failed(&core), "slow at the top");
    run_for(&mut core, SOC_UNKNOWN_AFTER_MS * 2, &at_96(2, false));
    assert!(!failed(&core), "unsaid for two minutes");
    let left = CHARGE_NOT_RISING_MS - SOC_UNKNOWN_AFTER_MS * 2;
    run_for(&mut core, left - 10_000, &at_96(2, false));
    assert!(!failed(&core), "not unsaid for long enough yet");
    run_for(&mut core, 10_000, &at_96(2, false));
    assert!(failed(&core), "unsaid for the whole time");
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
/// [`CHARGE_SOC_JUMP_CODE`] and goes on. The charge that jumped is no
/// normal one: the alarm clears once a later charge ends with no jump, as
/// the robot reaches its target or as the charger says it is done.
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
    let charge_task = core.charge_assignments[&robot].charge_task;
    for _ in 0..2 {
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.95, vec![])]);
        core.finish_tick();
    }
    assert_eq!(
        jump_alarm(&core),
        Some(AlarmGrade::Warning),
        "the charge that jumped is no normal one"
    );

    let let_go = RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: charge_task,
        error: probe_fleet_interface::CANCELLED.into(),
        handshake: None,
        attempt: 0,
    };
    core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.95, vec![let_go])]);
    core.finish_tick();
    assert!(!core.charge_assignments.contains_key(&robot));
    core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    core.finish_tick();
    let cycle = core
        .charge_assignments
        .get_mut(&robot)
        .expect("charges again");
    cycle.stage = ChargeStage::Charging;
    let next = cycle.charge_task;
    let done = RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: next,
    };
    core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.25, vec![done])]);
    core.finish_tick();
    assert_eq!(jump_alarm(&core), None, "the next normal charge ended");
}

/// The alarm of a charging robot whose `SoC` jumps past its target in one
/// reading, ending the charge on the spot.
fn jump_past_the_target(gap_ms: Option<u64>) -> bool {
    let robot = Uuid::new_v4();
    let mut core = charging_core(robot);
    let readings: &[f64] = if gap_ms.is_some() {
        &[0.40, f64::NAN, 0.55]
    } else {
        &[0.85, 0.96, 0.96]
    };
    for (i, soc) in readings.iter().enumerate() {
        if i == 2
            && let Some(gap) = gap_ms
        {
            core.clock.advance(gap).unwrap();
        }
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, *soc, vec![])]);
        core.finish_tick();
    }
    core.active_alarms()
        .any(|a| a.code.as_str() == CHARGE_SOC_JUMP_CODE && a.source == robot.to_string())
}

/// A jump read in the frame that also brings the charger's word that the
/// charge is done stands its alarm: the done is no normal end for it.
#[test]
fn a_jump_read_with_the_chargers_done_stands_its_alarm() {
    let robot = Uuid::new_v4();
    let mut core = charging_core(robot);
    core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.40, vec![])]);
    core.finish_tick();
    let done = RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: core.charge_assignments[&robot].charge_task,
    };
    core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.55, vec![done])]);
    core.finish_tick();
    assert!(
        core.active_alarms()
            .any(|a| a.code.as_str() == CHARGE_SOC_JUMP_CODE && a.source == robot.to_string())
    );
}

/// The same, the charger's done read off the frame's list of finished tasks.
#[test]
fn a_jump_read_with_the_chargers_done_in_the_frame_stands_its_alarm() {
    let robot = Uuid::new_v4();
    let mut core = charging_core(robot);
    core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.40, vec![])]);
    core.finish_tick();
    let mut done = charge_input(robot, 20.0, 0.0, false, 0.55, vec![]);
    done.reported_completed = vec![core.charge_assignments[&robot].charge_task];
    core.begin_tick(&[done]);
    core.finish_tick();
    assert!(
        core.active_alarms()
            .any(|a| a.code.as_str() == CHARGE_SOC_JUMP_CODE && a.source == robot.to_string())
    );
}

/// A jump read in the reading that reaches the target stands its alarm as
/// any jump does: the charge it ends is no normal one.
#[test]
fn a_jump_that_reaches_the_target_still_stands_its_alarm() {
    assert!(jump_past_the_target(None));
}

/// A rise is a jump only within [`SOC_JUMP_WINDOW_MS`] of the reading it is
/// read from: a reading older than that, kept across unreadable ones, is no
/// base for one.
#[test]
fn a_reading_older_than_the_window_is_no_base_for_a_jump() {
    assert!(!jump_past_the_target(Some(61_000)), "past the window");
    assert!(jump_past_the_target(Some(59_000)), "within it");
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

/// A trip the fleet's side called off with no note of why is still wanted, and says nothing
/// of the charger: it goes out again, to the same one.
#[test]
fn a_trip_the_fleet_called_off_and_forgot_goes_out_again() {
    for error in [
        probe_fleet_interface::ROUTE_UNKNOWN,
        probe_fleet_interface::CANCELLED,
    ] {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.finish_tick();
        let cycle = core.charge_assignments.get_mut(&robot).unwrap();
        cycle.stage = ChargeStage::EnRoute;
        let (trip, charger) = (cycle.nav_task, cycle.charger.clone());
        core.read_back.insert(trip, 0);
        let let_go = RobotTaskEvent::TaskFailed {
            robot_id: robot,
            task_id: trip,
            attempt: 0,
            error: error.to_owned(),
            door: None,
            handshake: None,
        };
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, false, 0.2, vec![let_go])]);
        core.finish_tick();
        assert!(
            standing(&core, CHARGE_FAILED_CODE, robot).is_none(),
            "{error}"
        );
        let cycle = &core.charge_assignments[&robot];
        assert_eq!(cycle.charger, charger, "{error}");
        assert_ne!(cycle.nav_task, trip, "{error}");
    }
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

    let ticks =
        usize::try_from((TRIP_STALL_MS + 2 * TRIP_CHECK_MS) / DEFAULT_TICK_DT_MS).expect("ticks");
    let mut cancelled = false;
    for _ in 0..ticks {
        let d = core.begin_tick(&[
            charge_input(robot, 90.0, 0.0, false, 0.25, vec![]),
            charge_input(other, 200.0, 0.0, true, 0.8, vec![]),
        ]);
        core.finish_tick();
        cancelled |= d
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: nav });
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
        let handed_over = d
            .interrupts
            .iter()
            .any(|i| i.robot_id == giver && i.interrupt == Interrupt::CancelTask { task_id: nav });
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
        d.interrupts
            .iter()
            .any(|i| i.robot_id == giver && i.interrupt == Interrupt::CancelTask { task_id: nav })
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
        let robot_at = |available: bool| charge_input(robot, 90.0, 0.0, available, 0.25, vec![]);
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
            aside: false,
        },
    );
    let d = core.begin_tick(&[charge_input(robot, 100.0, 0.0, false, 0.2, vec![])]);
    core.finish_tick();
    assert!(
        d.interrupts
            .iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: task }),
        "{:?}",
        d.interrupts
    );
    assert!(
        !core.charge_assignments.contains_key(&robot),
        "once its move ends"
    );
}

/// A robot that gave way off its charge trip is not called back while it moves aside,
/// though a charger is free for it and work is left: stopped at the end of its release,
/// it may still stand in the way it moves out of. It is not after its move was sent
/// round robots, lost and sent again, or read back by a restart either. Once the move
/// has ended it goes to charge.
#[test]
fn a_robot_giving_way_is_called_back_only_once_it_has() {
    let cancelled = |robot, task_id| RobotTaskEvent::TaskFailed {
        robot_id: robot,
        task_id,
        error: probe_fleet_interface::CANCELLED.to_owned(),
        handshake: None,
        door: None,
        attempt: 0,
    };
    let robot = Uuid::new_v4();
    let mut core = trip_core();
    let says = |events| [charge_input(robot, 100.0, 0.0, false, 0.2, events)];
    let mut low = says(vec![]);
    low[0].available = true;
    tick(&mut core, &low);
    let trip = core.charge_assignments[&robot].nav_task;
    core.confirm_dispatch(trip, robot);
    let give_way = super::super::GiveWay {
        node: "B".to_owned(),
        off: BTreeSet::new(),
    };
    core.yield_cancels.insert(trip, give_way);
    tick(&mut core, &says(vec![cancelled(robot, trip)]));
    core.submit_mission(nav_mission_to("A").0).unwrap();

    let moving = |core: &mut FleetCore, how: &str| {
        let aside = core.wait_moves[&robot].task;
        core.confirm_dispatch(aside, robot);
        let mut driving = says(vec![]);
        driving[0].reported_task = Some(aside);
        driving[0].reported_executing = Some(aside);
        let d = tick(core, &driving);
        assert!(!stop_sent(&d, robot, aside), "{how}: {:?}", d.interrupts);
        assert!(core.calling_back.is_empty(), "{how}");
        aside
    };
    let aside = moving(&mut core, "on its way");
    core.reroute_cancels.insert(aside, BTreeSet::new());
    tick(&mut core, &says(vec![cancelled(robot, aside)]));
    assert_ne!(core.wait_moves[&robot].task, aside, "sent round");
    let round = moving(&mut core, "sent round");
    let kept = through_the_ledger(&core, &[]);
    let mut core = trip_core();
    core.submit_mission(nav_mission_to("A").0).unwrap();
    core.restore(kept);
    assert_eq!(moving(&mut core, "after a restart"), round);

    let done = RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: round,
    };
    let mut there = says(vec![done]);
    there[0].available = true;
    there[0].position = (400.0, 0.0);
    tick(&mut core, &there);
    assert!(!core.wait_moves.contains_key(&robot));
    assert!(core.charge_assignments.contains_key(&robot), "to charge");
}

/// A robot heard without its charge for [`SOC_UNKNOWN_AFTER_MS`] stands
/// [`SOC_UNKNOWN_CODE`] until it says it. The seconds at its start before its
/// battery management is read raise nothing, and neither its silence nor the first
/// charge it says is a fall in charge.
#[test]
fn a_robot_that_never_says_its_charge_stands_an_alarm() {
    let robot = Uuid::new_v4();
    let mut core = trip_core();
    let ticks = usize::try_from(SOC_UNKNOWN_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks");
    let says = |battery: f64| vec![charge_input(robot, 100.0, 0.0, true, battery, vec![])];
    for _ in 0..ticks {
        core.begin_tick(&says(f64::NAN));
        core.finish_tick();
    }
    assert!(
        standing(&core, SOC_UNKNOWN_CODE, robot).is_none(),
        "not yet"
    );
    for _ in 0..2 {
        core.begin_tick(&says(f64::NAN));
        core.finish_tick();
    }
    let alarm = standing(&core, SOC_UNKNOWN_CODE, robot).expect("raised");
    assert_eq!(alarm.grade, AlarmGrade::Warning);

    core.begin_tick(&says(0.85));
    core.finish_tick();
    assert!(standing(&core, SOC_UNKNOWN_CODE, robot).is_none(), "said");

    // One that stops saying it is judged by the last it said, and stands it too.
    let mut unsaid = says(0.85);
    unsaid[0].battery_said = false;
    for _ in 0..ticks + 2 {
        core.begin_tick(&unsaid);
        core.finish_tick();
    }
    assert!(standing(&core, SOC_UNKNOWN_CODE, robot).is_some());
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
        core.site.work_done = WorkDone::Stay;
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
    let d1 = core.begin_tick(&[handed_over(
        low(true),
        CONTRACT_VERSION,
        &[capability::CHARGE_CONTACTOR],
    )]);
    assert_eq!(d1.dispatches.len(), 1);
    let nav_task = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(nav_task, robot);
    core.finish_tick();

    let mut back = announcing(on_boot(low(false), "b2", None), "b2");
    if let Some(announce) = back.handover.announce.as_mut() {
        announce.capabilities = vec![capability::CHARGE_CONTACTOR.to_owned()];
    }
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
        handed_over(input, CONTRACT_VERSION, &[capability::CHARGE_CONTACTOR])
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

/// People moved a robot off its charger before it took the charge: the charger is free
/// again and the robot is sent to one from where it is. Nudged at the contacts, or on the
/// charge already, it keeps its cycle.
#[test]
fn a_robot_moved_off_before_it_charges_lets_its_charger_go() {
    for (x, takes, keeps) in [
        (12.0, false, false),
        (19.5, false, true),
        (12.0, true, true),
    ] {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![])]);
        let charge = d.dispatches[0].task_uuid;
        assert_eq!(d.dispatches[0].spec.task_type, "charge");
        core.finish_tick();
        let mut moved = charge_input(robot, x, 0.0, true, 0.2, vec![]);
        moved.reported_executing = takes.then_some(charge);
        core.begin_tick(std::slice::from_ref(&moved));
        core.finish_tick();
        let cycle = core.charge_assignments.get(&robot);
        let kept = cycle.is_some_and(|c| c.charge_task == charge);
        assert_eq!(kept, keeps, "at {x}, charging {takes}");
        if keeps {
            continue;
        }
        let mut sent = Vec::new();
        for _ in 0..3 {
            sent.extend(core.begin_tick(std::slice::from_ref(&moved)).dispatches);
            core.finish_tick();
        }
        let kinds: Vec<_> = sent.iter().map(|d| d.spec.task_type.as_str()).collect();
        assert!(kinds.contains(&"navigate"), "driven there again: {kinds:?}");
        assert!(!kinds.contains(&"charge"), "{kinds:?}");
    }
}

/// People moved a robot off its charger while the fleet did not hear it, or was gone: where it
/// says it stands as it is heard is not where it was asked to charge. The charger is free
/// again, and one found at its charger keeps its cycle.
#[test]
fn a_robot_found_off_its_charger_lets_it_go_whoever_saw_it_there() {
    for restarted in [false, true] {
        for stage in [ChargeStage::Docking, ChargeStage::Charging] {
            for (x, keeps) in [(12.0, false), (19.5, true)] {
                let (robot, mut core, _, _) = en_route_to_dock();
                let cycle = core.charge_assignments.get_mut(&robot).unwrap();
                let nav = cycle.nav_task;
                let charge = cycle.charge_task;
                let mut events = vec![RobotTaskEvent::TaskCompleted {
                    robot_id: robot,
                    task_id: nav,
                }];
                if restarted || stage == ChargeStage::Charging {
                    cycle.stage = stage;
                    events.clear();
                }
                if restarted {
                    let mut again = charge_core();
                    again.restore(through_the_ledger(&core, &[]));
                    core = again;
                }
                let found = charge_input(robot, x, 0.0, true, 0.2, events);
                core.begin_tick(std::slice::from_ref(&found));
                let cycle = core.charge_assignments.get(&robot);
                let kept = cycle.is_some_and(|c| c.charge_task == charge);
                assert_eq!(kept, keeps, "at {x}, {stage:?}, restarted {restarted}");
            }
        }
    }
}

/// A robot that works its charger over its own PIO is asked to charge at the entry node of
/// the dock, short of the charger. It has not left it there, nor on its way in.
#[test]
fn a_robot_before_its_charger_has_not_left_it() {
    for (x, y, keeps) in [(20.0, 0.0, true), (20.8, 0.0, true), (20.0, 5.0, false)] {
        let mut core = core_at_dock_with(
            equipment_port(ProtocolExecutor::Robot),
            vec![pinned("p-1")],
            0.0,
        )
        .with_charger(Box::new(StubCharger::new("EQ-1", (21.5, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
        let robot = Uuid::new_v4();
        core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.finish_tick();
        let cycle = core.charge_assignments.get_mut(&robot).unwrap();
        cycle.stage = ChargeStage::Docking;
        assert_eq!(cycle.dock_node.as_deref(), Some("D"));
        core.begin_tick(&[fitted_input(robot, x, y, true, 0.2, vec![])]);
        let kept = core.charge_assignments.contains_key(&robot);
        assert_eq!(kept, keeps, "at {x} {y}");
    }
}

/// A charge at a charger the fleet commands says which node the charger stands on. The
/// robot may last have passed another.
#[test]
fn a_charge_names_the_node_of_its_charger() {
    let mut core = charge_core();
    let robot = Uuid::new_v4();
    let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![])]);
    let node = core.world.as_ref().unwrap().nearest_node_id(20.0, 0.0);
    let target = d.dispatches[0].spec.target.as_ref().map(TaskBinding::place);
    assert!(node.is_some());
    assert_eq!(target, node);
}

/// A robot that ends its charge by itself charged enough if it has what the fleet was
/// charging it to: it may charge no fuller. Short of that the charge failed.
#[test]
fn a_charge_the_robot_ends_is_done_at_the_fleets_target() {
    for (battery, done) in [(0.9, true), (0.7, false)] {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let (_, charge) = charging_at_any(&mut core, robot);
        let ended = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: charge,
            error: probe_fleet_interface::CHARGE_ENDED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, battery, vec![ended])]);
        let completed = event_names(&core).contains(&"ChargingCompleted");
        assert_eq!(completed, done, "at {battery}");
        let failed = standing(&core, CHARGE_FAILED_CODE, robot).is_some();
        assert_eq!(failed, !done, "at {battery}");
        assert_eq!(dock_status(&core), ChargerStatus::Available);
    }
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

/// Two robots let on whose shadows each reach the other's body are both
/// paused, and a warning stands on each naming the other by serial number;
/// once one is no longer paused for the other, both warnings clear.
#[test]
fn two_robots_paused_for_each_other_stand_under_a_warning() {
    let (mut core, [a, b], mut inputs) = crossing(-1.0, false);
    core.releases.get_mut(&a).unwrap().until = 1;
    inputs[0].release = Some(ReleaseHeld::dispatched(1));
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
    inputs[1].reported_task = None;
    inputs[1].reported_executing = None;
    core.begin_tick(&inputs);
    assert_eq!(warning(&core, a), None);
    assert_eq!(warning(&core, b), None);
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
    assert_eq!(
        d2.dispatches[0].spec.target,
        Some(TaskBinding::node("B")),
        "the charger's node, and not its port"
    );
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

/// Once a stop lets the solution go its roster is withdrawn, and what the robots are fitted
/// with goes with it: a robot of low charge is not told to be unfit for its chargers then.
/// Served again, one that is unfit is.
#[test]
fn a_robot_whose_roster_a_stop_withdrew_is_not_named_unfit() {
    let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
    let robot = Uuid::new_v4();
    core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.9, vec![])]);
    core.begin_stop(false);
    assert!(core.stop_drained());

    let bare = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
    core.begin_tick(std::slice::from_ref(&bare));
    assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
    // Why it is not sent to charge is said all the same.
    let ticks = usize::try_from(CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    for _ in 0..ticks {
        core.begin_tick(std::slice::from_ref(&bare));
    }
    let waiting = standing(&core, CHARGE_WAITING_CODE, robot).expect("it needs charging");
    assert_eq!(waiting.params["variant"], "stopped");

    core.resume_service();
    core.begin_tick(&[bare]);
    assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_some());
}

/// A charger the fleet commands is no use to a robot that says it cannot charge when told
/// to: it would stand there refusing, and keep the charger from the others.
#[test]
fn a_robot_that_says_it_cannot_charge_is_not_sent_to_a_commanded_charger() {
    use probe_fleet_interface::CONTRACT_VERSION;
    let fitted = || vec![capability::CHARGE_CONTACTOR];
    // A roster that leaves it out is right about the robot, and sends it nowhere either.
    for (on_roster, announced, goes) in [
        (true, vec![], false),
        (false, vec![], false),
        (true, fitted(), true),
    ] {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let mut input = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
        if on_roster {
            input.capabilities.add(capability::CHARGE_CONTACTOR);
        }
        let d = core.begin_tick(&[handed_over(input, CONTRACT_VERSION, &announced)]);
        assert_eq!(d.dispatches.len(), usize::from(goes), "{:?}", d.dispatches);
        let held = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_some();
        assert_eq!(held, !goes);
    }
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

/// A robot that just booted has not said what it has fitted: it is not named unfit
/// for the chargers until it has had the time to say.
#[test]
fn a_robot_still_to_announce_what_it_has_fitted_is_not_named_unfit() {
    let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
    let robot = Uuid::new_v4();
    let booted = on_boot(
        fitted_input(robot, 0.0, 0.0, true, 0.2, vec![]),
        "b1",
        Some("b1"),
    );
    for _ in 0..3 {
        core.begin_tick(std::slice::from_ref(&booted));
        core.finish_tick();
    }
    assert!(core.announcing_soon(robot));
    assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());

    let ticks = crate::readiness::ANNOUNCE_GRACE_MS / DEFAULT_TICK_DT_MS;
    for _ in 0..=ticks {
        core.begin_tick(std::slice::from_ref(&booted));
        core.finish_tick();
    }
    assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_some());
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
/// charger the fleet picks. The robot stays at the origin, which passes for the
/// charger. Returns the charger and the charge task.
fn charging_at_any(core: &mut FleetCore, robot: Uuid) -> (String, Uuid) {
    let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    assert_eq!(d1.dispatches.len(), 1, "sent to charge");
    let nav = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(nav, robot);
    let cycle = core.charge_assignments.get_mut(&robot).unwrap();
    cycle.docked_at = Some((0.0, 0.0));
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
    let two_chargers =
        || charge_core().with_charger(Box::new(StubCharger::new("dock-2", (10.0, 0.0), 7_000.0)));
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
    core.begin_tick(&[charge_input(robot, 0.0, 0.0, false, 0.95, vec![])]);
    let stopped = RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: charge,
        error: "cancelled".to_owned(),
        handshake: None,
        attempt: 0,
    };
    core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.95, vec![stopped])]);
    assert!(!core.charge_assignments.contains_key(&robot));
    assert!(standing(&core, CHARGE_FAILED_CODE, robot).is_none());
}

/// A robot people moved off the charger mid-charge ends the cycle and is
/// noted for the operator. Nothing later would clear it, so no alarm stands.
#[test]
fn a_robot_pulled_off_the_charger_is_noted_and_stands_as_no_alarm() {
    use probe_fleet_interface::equipment::PayloadHolder;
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
            cause: Some(HandshakeCause::MovedOff),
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

/// A docking tolerance missed mid-charge is an ordinary failed charge: the
/// charge-failed alarm stands, and no pull-off note is made.
#[test]
fn a_tolerance_miss_mid_charge_is_an_ordinary_failed_charge() {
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
            phase: TransferPhase::During,
            stage: 3,
            branch: None,
            cause: Some(HandshakeCause::PoseTolerance),
            retries_used: 0,
            payload: PayloadHolder::Unknown,
        }),
        attempt: 0,
    };
    core.begin_tick(&[fitted_input(robot, 20.5, 0.0, false, 0.5, vec![missed])]);
    assert!(!core.charge_assignments.contains_key(&robot));
    assert!(standing(&core, CHARGE_FAILED_CODE, robot).is_some());
    let noted = core.event_log().events().iter().any(|e| {
        matches!(
            e,
            ProbeEvent::AlarmRaised { alarm_code, .. } if alarm_code == PULLED_OFF_CHARGER_CODE
        )
    });
    assert!(!noted, "no pull-off note for a tolerance miss");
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

/// The same withdrawal from two sources in one tick — restored from the
/// ledger and sent again by the upstream — is one withdrawal: it holds the
/// carried order, it does not hold and settle it at once.
#[test]
fn a_withdrawal_restored_and_sent_again_holds_the_order_once() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    holds_when_withdrawn(&mut core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    core.restore(FleetPersistSnapshot {
        withdrawals: vec![HostWithdrawal::new("MES-H", "")],
        ..FleetPersistSnapshot::default()
    });
    host.cancel("MES-H");
    report(&mut core, carrier, Vec::new());
    assert_eq!(core.held().len(), 1);
    assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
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
    core.set_site_policy(wait.clone());
    core.begin_stop(false);
    assert!(!core.stop_drained(), "the stop waits for the held mission");
    core.settle_held(mission, &Settlement::Unknown).unwrap();
    assert!(core.stop_drained());

    let (mut core, _host, _carrier, _mission) = held_transport();
    core.set_site_policy(wait);
    core.begin_stop(true);
    assert!(core.stop_drained(), "an immediate stop is always inherited");
}

/// Failing on the way to the pickup for the last time: nothing was handed over, the order
/// fails and the payload never left.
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
    core.on_its_last_try();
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

/// A robot off its charge that goes on saying a speed while its place stays keeps its
/// charger no longer than work is waited for from a robot that names none. Nor does one
/// that drives about from there; one that may yet be on its way to the charger does.
#[test]
fn a_robot_off_its_charge_that_says_it_moves_lets_the_charger_go() {
    const WINDOW_MS: u64 = 70_000;
    for (motion, on_its_way, let_go) in [
        (PlaceMotion::Stands, false, true),
        (PlaceMotion::Moves, false, true),
        (PlaceMotion::Moves, true, false),
    ] {
        let (mut core, robot, _) = releasing_at_direct_charger();
        core.set_claim_window_ms(WINDOW_MS);
        if on_its_way {
            let trip = core.charge_assignments[&robot].nav_task;
            let way = ["A", "M", "B"].map(str::to_owned).to_vec();
            core.take_route(robot, trip, way, (0.0, 0.0));
        }
        let mut says = fitted_input(robot, 20.0, 0.0, false, 0.95, vec![]);
        says.drive.speed = 0.08;
        says.placing.motion = motion;
        let mut hears_for = |ms: u64| {
            for _ in 0..ms / DEFAULT_TICK_DT_MS {
                tick(&mut core, std::slice::from_ref(&says));
            }
            core.charge_assignments.contains_key(&robot)
        };
        assert!(hears_for(WINDOW_MS - 2_000), "{motion:?} {on_its_way}");
        assert_eq!(hears_for(4_000), !let_go, "{motion:?} {on_its_way}");
    }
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

/// A person cancelling the update cancels its hold task, mission and order
/// the way any cancel does: nothing fails. The alarm goes down and the robot
/// returns to the pool.
#[test]
fn a_cancelled_update_cancels_its_order_and_returns_the_robot() {
    let (mut core, robot, hold, _) = held_for_update();
    core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Failed("x".to_owned()));
    let before = core.event_log().events().len();

    assert!(core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Cancelled));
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
        !core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Cancelled),
        "nothing is held any more"
    );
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
            CONTRACT_VERSION,
            &[capability::CHARGE_CONTACTOR],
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
        release: Some(ReleaseHeld::dispatched(0)),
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
            CONTRACT_VERSION,
            &[capability::CHARGE_CONTACTOR],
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
        release: Some(ReleaseHeld {
            revision: 7,
            until: u32::try_from(released.until).unwrap(),
            beyond_mm: 0,
        }),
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
    // Numbering goes on from the number the robot echoes, never below it, and the
    // release names the route as the dispatch did, from what the ledger kept of it.
    assert!(taken.revision >= 7, "{}", taken.revision);
    assert!(!released.route_hash.is_empty());
    assert_eq!(taken.route_hash, released.route_hash);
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
            CONTRACT_VERSION,
            &[capability::CHARGE_CONTACTOR],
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
        release: Some(ReleaseHeld::dispatched(
            u32::try_from(released.until).unwrap(),
        )),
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
    let mut drives = full.clone();
    drives.drive.speed = 0.4;
    for _ in 0..(HANDSHAKE_STOP_MARGIN_MS / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&drives));
    }
    assert!(
        core.charge_assignments.contains_key(&robot),
        "it may be on its way there still"
    );
    core.begin_tick(std::slice::from_ref(&full));
    assert!(
        !core.charge_assignments.contains_key(&robot),
        "let go past the bound"
    );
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

/// A robot that needs charging where the fleet has no charger at all is
/// told so, not that every charger it fits is taken.
#[test]
fn a_robot_needing_charge_where_there_is_no_charger_says_so() {
    let mut core = core_with_world().with_energy_policy(0.3, 0.9);
    let robot = Uuid::new_v4();
    let ticks = usize::try_from(CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks") + 2;
    for _ in 0..ticks {
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.1, vec![])]);
        core.finish_tick();
    }
    let alarm = standing(&core, CHARGE_WAITING_CODE, robot).expect("raised");
    assert_eq!(alarm.params["variant"], "no_charger");
}

/// A robot on its way to a wait node is called back to charge only once it
/// may charge again: called back while it waits out a failed charge, it
/// would be stopped for a charge that does not start.
#[test]
fn a_robot_waiting_out_a_failed_charge_is_not_called_back_to_charge() {
    let run = |waited: bool| {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let wait_task = Uuid::new_v4();
        core.wait_moves.insert(
            robot,
            ParkMove {
                task: wait_task,
                node: "A".to_owned(),
                accepted: true,
                keeps_off_ends: false,
                aside: false,
            },
        );
        let now = core.clock.sim_time_ms();
        core.failed_charges.insert(
            robot,
            super::super::ChargeWait {
                charger: ChargerId::from("dock"),
                reason: CHARGE_NOT_RISING.to_owned(),
                wait_ms: 60_000,
                next_ms: if waited { now } else { now + 600_000 },
            },
        );
        let mut moving = charge_input(robot, 10.0, 0.0, false, 0.2, vec![]);
        moving.reported_task = Some(wait_task);
        moving.reported_executing = Some(wait_task);
        let d = core.begin_tick(&[moving]);
        sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait_task })
    };
    assert!(!run(false), "not before it may charge again");
    assert!(run(true), "called back once it may");
}

/// A charge cycle let go when its robot's breaker trips ends its tasks: a
/// robot still reporting one is told to stop it, not taken for one on a
/// task the fleet does not know, and a late completion of it is left.
#[test]
fn a_charge_let_go_for_a_trip_takes_its_robots_late_reports_as_ended() {
    let mut core = charge_core();
    let robot = Uuid::new_v4();
    let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    let nav = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(nav, robot);
    core.finish_tick();
    let mut tripped = charge_input(robot, 5.0, 0.0, false, 0.2, vec![]);
    tripped.tripped = true;
    core.begin_tick(&[tripped.clone()]);
    core.finish_tick();

    let mut late = tripped;
    late.reported_task = Some(nav);
    late.reported_executing = Some(nav);
    late.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: nav,
    }];
    core.begin_tick(&[late]);
    core.finish_tick();
    assert!(task_mismatch(&core, robot).is_none());
    let completed = core
        .event_log()
        .events()
        .iter()
        .filter(|e| matches!(e, ProbeEvent::TaskCompleted { task_id, .. } if *task_id == nav.to_string()))
        .count();
    assert_eq!(completed, 0);
}

/// `robot` stands on the dock, and the charge sent it there is not answered yet, or is.
/// Returns the charge's task.
fn charge_sent(core: &mut FleetCore, robot: Uuid, answered: bool) -> Uuid {
    let sent = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    let nav = sent.dispatches[0].task_uuid;
    core.confirm_dispatch(nav, robot);
    let mut arrived = charge_input(robot, 20.0, 0.0, true, 0.2, vec![]);
    arrived.reported_completed = vec![nav];
    let charge = core.begin_tick(&[arrived]).dispatches[0].task_uuid;
    if answered {
        core.confirm_dispatch(charge, robot);
    }
    charge
}

/// A robot may list its charge as finished before its answer to it is read. The charge
/// is recorded all the same, and settles what an earlier one left standing.
#[test]
fn a_charge_done_before_its_answer_is_recorded_as_done() {
    for answered in [true, false] {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let charge = charge_sent(&mut core, robot, answered);
        let charger = ChargerId("dock".to_owned());
        core.note_failed_charge(robot, &charger, "path_failed");
        let mut done = charge_input(robot, 20.0, 0.0, true, 0.6, vec![]);
        done.reported_completed = vec![charge];
        core.begin_tick(&[done]);
        core.finish_tick();
        core.confirm_dispatch(charge, robot);

        assert!(!core.charge_assignments.contains_key(&robot));
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        let completed = event_names(&core).contains(&"ChargingCompleted");
        assert!(completed, "answered first: {answered}");
        let left = standing(&core, CHARGE_FAILED_CODE, robot);
        assert!(left.is_none(), "answered first: {answered}: {left:?}");
    }
}

/// A charge that ends short before its answer is read is noted as one that ends short
/// after it: the same alarm, for the same reason, and the same wait.
#[test]
fn a_charge_ended_short_before_its_answer_stands_the_same_alarm() {
    let ends = [
        (probe_fleet_interface::CHARGE_STOPPED, CHARGE_STOPPED_CODE),
        ("handshake", CHARGE_FAILED_CODE),
    ];
    for (error, code) in ends {
        let alarm = |answered| {
            let mut core = charge_core();
            let robot = Uuid::new_v4();
            let charge = charge_sent(&mut core, robot, answered);
            let failed = RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: charge,
                error: error.to_owned(),
                handshake: None,
                attempt: 0,
            };
            core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![failed])]);
            core.finish_tick();
            core.confirm_dispatch(charge, robot);
            assert!(!core.charge_assignments.contains_key(&robot));
            let alarm = standing(&core, code, robot).expect("raised");
            alarm.params.clone()
        };
        assert_eq!(alarm(false), alarm(true), "{error}");
    }
}

/// A charge trip whose way to its first node another robot stands on does not go
/// out and is no failed charge: the robot keeps its charger and is sent once the
/// way is free.
#[test]
fn a_charge_trip_waits_for_the_way_off_its_link_and_keeps_its_charger() {
    let mut core = charge_core();
    let robot = Uuid::new_v4();
    let mut robots = [
        handed_over(
            charge_input(robot, 7.0, 0.0, true, 0.1, Vec::new()),
            CONTRACT_VERSION,
            &[capability::CHARGE_CONTACTOR],
        ),
        handed_over(
            input(Uuid::new_v4(), 10.0, 0.0, false),
            CONTRACT_VERSION,
            &[],
        ),
    ];
    for _ in 0..3 {
        let held = core.begin_tick(&robots);
        core.finish_tick();
        assert!(held.dispatches.is_empty(), "{held:?}");
    }
    assert!(core.charge_assignments.contains_key(&robot));
    assert!(!core.failed_charges.contains_key(&robot));
    robots[1].position = (10.0, 30.0);
    let sent = core.begin_tick(&robots);
    assert_eq!(sent.dispatches.len(), 1, "{sent:?}");
    assert_eq!(sent.dispatches[0].robot_id, robot);
}

/// A robot kept from every drive needs charging: one found moving on its own, and one that
/// has yet to announce the boot it runs. It waits for a person, or for its word, and not for
/// a charger: that none is free is not said of it.
#[test]
fn a_robot_that_may_not_be_sent_to_charge_stands_no_charge_waiting() {
    for why in ["nothing", "stray", "unannounced"] {
        let robot = Uuid::new_v4();
        let mut core = charge_core();
        let mut low = charge_input(robot, 0.0, 0.0, why != "nothing", 0.1, vec![]);
        match why {
            "stray" => {
                let stray =
                    super::super::uncommanded::Stray::kept("no_task", None, BTreeMap::new());
                core.restore_stray(robot, stray);
            }
            "unannounced" => low.handover.report.boot_id = Some("b2".to_owned()),
            _ => {}
        }
        for _ in 0..CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS + 2 {
            tick(&mut core, std::slice::from_ref(&low));
        }
        assert!(core.charge_assignments.is_empty(), "{why}");
        let stands = standing(&core, CHARGE_WAITING_CODE, robot).is_some();
        assert_eq!(stands, why == "nothing", "{why}");
    }
}

/// Writes charger `id`'s list of robot models into the core's world.
fn list_models(core: &mut FleetCore, id: &str, models: &[&str]) {
    let world = core.world.as_mut().expect("a world");
    world.design.charge_models.insert(
        id.to_owned(),
        models.iter().map(|m| (*m).to_owned()).collect(),
    );
}

/// `input` as a robot of `model`.
fn of_model(mut input: RobotInput, model: &str) -> RobotInput {
    input.model_id = Some(model.to_owned());
    input
}

/// A charger whose type lists robot models takes only those, the fleet's own
/// command as much as a protocol the robot runs: no other model, none when the
/// list is empty, and no robot whose model the fleet does not know. The alarm
/// says it is the list, whatever else the robot lacks.
#[test]
fn a_charger_takes_only_the_models_its_type_lists() {
    let commanded = |models: &[&str]| {
        let mut core = charge_core();
        list_models(&mut core, "dock", models);
        core
    };
    let by_protocol = |models: &[&str]| {
        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        list_models(&mut core, "EQ-1", models);
        core
    };
    let robot = Uuid::new_v4();
    let plain = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
    let fitted = fitted_input(robot, 0.0, 0.0, true, 0.2, vec![]);
    for (list, model) in [
        (&["lift"][..], Some("roll")),
        (&["lift"][..], None),
        (&[][..], Some("lift")),
    ] {
        for (mut core, input) in [
            (Box::new(commanded(list)), &plain),
            (Box::new(by_protocol(list)), &fitted),
            // Unfitted too: refitting it would change nothing.
            (Box::new(by_protocol(list)), &plain),
        ] {
            let mut input = input.clone();
            input.model_id = model.map(str::to_owned);
            let d = core.begin_tick(std::slice::from_ref(&input));
            assert!(
                d.dispatches.is_empty(),
                "{list:?} {model:?}: {:?}",
                d.dispatches
            );
            assert!(core.charging_robots().is_empty(), "{list:?} {model:?}");
            let alarm = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).expect("raised");
            assert_eq!(alarm.params["variant"], "model", "{list:?} {model:?}");
        }
    }
    for (mut core, input) in [
        (Box::new(commanded(&["roll", "lift"])), plain),
        (Box::new(by_protocol(&["lift"])), fitted),
    ] {
        let d = core.begin_tick(&[of_model(input, "lift")]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
    }
    // A listed model that lacks what the protocol asks is told that, not the list.
    let mut core = by_protocol(&["lift"]);
    core.begin_tick(&[of_model(
        charge_input(robot, 0.0, 0.0, true, 0.2, vec![]),
        "lift",
    )]);
    let alarm = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).expect("raised");
    assert!(!alarm.params.contains_key("variant"), "{:?}", alarm.params);
}

/// The nearer charger is passed over when it does not take the robot's model.
#[test]
fn a_robot_goes_past_a_charger_that_does_not_take_its_model() {
    let mut core =
        charge_core().with_charger(Box::new(StubCharger::new("near", (0.0, 0.0), 7_000.0)));
    list_models(&mut core, "near", &["roll"]);
    let robot = Uuid::new_v4();
    core.begin_tick(&[of_model(
        charge_input(robot, 0.0, 0.0, true, 0.2, vec![]),
        "lift",
    )]);
    assert_eq!(core.charge_assignments[&robot].charger.as_str(), "dock");
}

/// The list reaches the judgement from the placement an installed world carries.
#[test]
fn an_installed_world_keeps_each_chargers_list() {
    let (graph, zones) = line_world();
    let mut placed = equipment("dock");
    placed.charge_models = Some(vec!["lift".to_owned()]);
    let world = WorldContext::with_ports_and_equipment(graph, zones, &[], &[placed]);
    assert!(world.charger_takes("dock", Some("lift")));
    assert!(!world.charger_takes("dock", Some("roll")));
    assert!(!world.charger_takes("dock", None));
    assert!(world.charger_takes("another", None));
}
