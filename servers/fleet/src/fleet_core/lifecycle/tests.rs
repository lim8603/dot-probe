use super::super::tests::noted;
use super::super::tests::{
    alarm_on, beside_the_link, cancels, detour_core, driving_to_c, forget_route, held_for_update,
    held_transport, hold_ticks, laden_core, link, order_alarm_on, released, run_dispatches,
    takes_new_work,
};
use super::super::tests::{
    announcing, back_without, cancelled_by_robot, charge_core, charge_input, charging_core,
    core_at_port, core_on_line, core_with_world, declare_pallet, driving, ending_of,
    equipment_port, event_names, fake_wall, finished, full_fidelity, handed_over,
    held_for_want_of_a_route, hold_release, input, line_graph, line_route, line_world, loader,
    nav_caps, nav_mission_to, node, off_graph_alarm, on_boot, on_its_way, order_state, parts_of,
    pinned, pinned_steps_order, push_core, refusal, released_over, releasing, report,
    restarted_while_driving, rf_loader, routes_judged, sensing, sent_to, set_wall, square_zone,
    standing, steps_order, stop_sent, task_mismatch, through_the_ledger, tick_n, transport_order,
    transport_past_the_pickup, two_way, with_serial, with_upstream, world_without_a, x_of,
};
use super::super::tests::{off_at, off_link};
use super::super::{
    AlarmGrade, AlarmRecovery, Arc, BTreeSet, CAPABILITY_MISSING_CODE, CHARGE_SOC_JUMP_CODE,
    CONTRACT_UNSUPPORTED_CODE, CONTRACT_VERSION, DEFAULT_DRIVE_STALL_TIMEOUT_MS,
    DEFAULT_TICK_DT_MS, FleetCore, FleetPersistSnapshot, GiveWay, HashMap, HostOrder,
    HostOrderState, Interrupt, LOST, MissionState, NodeWait, ORDER_BEHIND_IDLE_CODE, OrderIntent,
    OrderSource, OrderState, Overrides, PAYLOAD_MISMATCH_CODE, ParkMove, Phase, ProbeEvent,
    ProcessOutcome, ProtocolExecutor, ROBOT_NOT_ANNOUNCED_CODE, ROBOT_PIO_MISSING_CODE,
    ROUTE_UNAVAILABLE_CODE, ReclaimAction, ReclaimOutcome, ReclaimVerdict, RejectionReason,
    RobotInput, RouteGraph, RouteProgress, TaskBinding, TickTimes, TrafficTurn, UnstartedOnStop,
    Uuid, WaitKind, WorldContext, WorldParts, node_constraint, order_alarm, stands_in,
};
use super::super::{
    CHARGE_HELD_LADEN_CODE, DRIVE_STALLED_CODE, STRANDED_ON_LINK_CODE, SW_UPDATE_FAILED_CODE,
    TaskState, UpdateOutcome,
};
use super::super::{HoldError, PayloadPlace, Settlement};
use super::super::{ROUTE_CHANGED_CODE, alarm_params};
use crate::mission::{Mission, MissionSpec};
use crate::readiness::ANNOUNCE_GRACE_MS;
use crate::task::{Task, TaskDag};
use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::{Capabilities, capability};
use probe_host_interface::{
    HostCancelKind, HostEndReason, HostRejectionReason, HostSystem, HostWithdrawal,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, RouteNode, Zone};

/// Reloading the world keeps what the site switched off — the repair is not
/// over. Had the overrides lived inside the world, they would vanish here.
#[test]
fn reloading_the_world_keeps_what_the_site_switched_off() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let id = robot.to_string();
    core.set_overrides(Overrides::from_wire([("robot", id.as_str(), false)]));

    let (graph, zones) = line_world();
    core.set_world(graph, zones);

    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let reported = input(robot, 0.0, 0.0, true);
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

/// Under a longer park limit the robot the default leaves where it is is moved.
#[test]
fn a_longer_park_limit_moves_a_robot_from_farther_away() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let (graph, zones) = world_without_a("B");
    core.reserve_world(parts_of(graph, zones));
    core.set_park_limit_m(25.0);

    let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let target = decision.dispatches[0].spec.target.as_ref();
    assert_eq!(
        target.map(TaskBinding::place),
        Some("B"),
        "20 m is within 25 m"
    );
    assert!(core.world_reserved(), "the swap waits for it");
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

/// What the fleet noted against a cancelled mission's tasks leaves with the
/// mission, as a failed mission's does.
#[test]
fn a_cancelled_mission_leaves_nothing_noted_against_its_tasks() {
    let (mut core, _robot, leg, mission) = core_with_work_under_way();
    core.door_detours
        .insert(leg, BTreeSet::from(["L1".to_owned()]));
    core.reroutes.insert(leg, off_at(&["L2"]));
    core.failed_unstarted.insert(leg);

    core.cancel_mission(mission).unwrap();
    core.retire_finished(&[]);
    assert!(!core.door_detours.contains_key(&leg));
    assert!(!core.reroutes.contains_key(&leg));
    assert!(!core.failed_unstarted.contains(&leg));
}

/// A held mission whose leg the hold cancelled is judged at a swap by that
/// leg's place too: resumed, it would be sent where the new world has no place.
#[test]
fn a_held_mission_whose_cancelled_leg_the_new_world_lacks_is_not_resumed() {
    let (mut core, _host, _carrier, _delivery) = transport_past_the_pickup();
    let mission = core.missions()[0].id();
    assert!(
        core.try_hold(
            mission,
            super::super::EndReason::SolutionStop,
            super::super::HeldOutcome::MissionFailed
        )
        .is_some()
    );
    let (graph, zones) = short_world();
    core.reserve_world(parts_of(graph, zones));
    core.begin_tick(&[]);
    core.finish_tick();
    assert!(!core.world_reserved());
    assert_eq!(
        core.resume_held(mission.as_uuid()),
        Err(HoldError::NotResumable)
    );
}

/// A swap goes on over a held mission whose place the new world lacks; the
/// swap cancels its work, but only a person who finds the payload ends it.
#[test]
fn a_held_mission_whose_target_the_new_world_lacks_waits_for_a_person() {
    let (mut core, host, carrier, mission) = held_transport();
    let (graph, zones) = short_world();
    core.reserve_world(parts_of(graph, zones));
    core.begin_tick(&[]);
    core.finish_tick();
    assert!(!core.world_reserved(), "the hold did not hold the swap");

    let id = crate::ids::MissionId::from_uuid(mission);
    assert_eq!(
        core.missions()
            .iter()
            .find(|m| m.id() == id)
            .unwrap()
            .state(),
        MissionState::Running,
        "held, not ended"
    );
    assert!(core.held().contains_key(&id));
    assert!(!order_state(&core, "MES-H").is_terminal());
    assert!(!takes_new_work(&mut core, carrier), "its robot locked");
    assert_eq!(
        core.resume_held(mission),
        Err(HoldError::NotResumable),
        "where it went is gone"
    );

    assert_eq!(
        core.settle_held(mission, &Settlement::Unknown),
        Ok(PayloadPlace::Unknown)
    );
    assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
    assert_eq!(ending_of(&host).0, HostOrderState::Cancelled);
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

/// The wire spelling is uppercase and matches `proto/order.proto`
/// (`MES` / `WMS` / `ORDER_SIM`), not the Rust identifier `{:?}` would print.
#[test]
fn the_wire_vocabulary_is_uppercase() {
    assert_eq!(OrderSource::Mes.as_wire(), "MES");
    assert_eq!(OrderSource::Wms.as_wire(), "WMS");
    assert_eq!(OrderSource::OrderSimulator.as_wire(), "ORDER_SIM");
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

/// An immediate stop cancels everything, the work under way included: that ends once its
/// robot says that it let it go, which the stop does not wait for.
#[test]
fn an_immediate_stop_cancels_everything() {
    let mut core = core_with_world();
    let (_host, robot, task) = one_order_under_way_one_waiting(&mut core);

    let interrupts = core.begin_stop(true);
    assert_eq!(interrupts, vec![(robot, task)]);
    assert_eq!(order_state(&core, "MES-A"), OrderState::Processing);
    assert_eq!(order_state(&core, "MES-B"), OrderState::Cancelled);
    assert!(core.stop_drained());
    tick_n(&mut core, 1, &[cancelled_by_robot(robot, task)]);
    assert_eq!(order_state(&core, "MES-A"), OrderState::Cancelled);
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

/// The bound robot's roster is not its word: one whose roster lists the PIO
/// module but whose boot did not announce it fitted is held from the pick
/// like one without it, and is sent once it announces the module. One that
/// booted and has not announced yet is held too, with no alarm. See ADR-088.
#[test]
fn a_bound_robot_that_did_not_announce_the_ports_pio_module_is_not_sent_the_pick() {
    use probe_fleet_interface::CONTRACT_VERSION;
    let (mut core, robot) = held_for_a_body("MES-RF-UNSAID", rf_loader);
    let alarm_up = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == ROBOT_PIO_MISSING_CODE)
    };
    let said = |fitted: &[&str]| handed_over(rf_loader(robot, 20.0), CONTRACT_VERSION, fitted);

    let contact = equipment_port(ProtocolExecutor::Robot).node_id;
    core.reserve_world(world_with_the_body(&contact));
    // Booted and not yet announced: what it carries is not known yet.
    let booted = on_boot(rf_loader(robot, 20.0), "b1", Some("b1"));
    let early = core.begin_tick(&[booted]);
    core.finish_tick();
    assert!(!core.world_reserved());
    assert!(early.dispatches.is_empty(), "{early:?}");
    assert!(!alarm_up(&core), "no alarm before it announced");
    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    let silent = core.begin_tick(&[on_boot(rf_loader(robot, 20.0), "b1", Some("b1"))]);
    core.finish_tick();
    assert!(silent.dispatches.is_empty(), "{silent:?}");
    assert!(alarm_up(&core), "named once it has not announced in time");

    let next = core.begin_tick(&[said(&[capability::LOAD_HANDLING])]);
    core.finish_tick();
    assert!(next.dispatches.is_empty(), "{next:?}");
    assert!(alarm_up(&core));

    let fitted = core.begin_tick(&[said(&[capability::LOAD_HANDLING, capability::PIO_RF])]);
    assert_eq!(fitted.dispatches.len(), 1);
    core.finish_tick();
    assert!(!alarm_up(&core));
}

/// A pick no robot has been given yet, whose only candidate robot booted and
/// has not announced the port's PIO module, stands the PIO alarm once the
/// announcement is overdue, as a pick already bound to that robot does. So it
/// does for a payload the solution declares, which the robot takes as well.
#[test]
fn an_unassigned_pick_stands_the_pio_alarm_on_a_robot_that_does_not_announce() {
    for declared in [true, false] {
        an_unassigned_pick_for_a_robot_that_does_not_announce(declared);
    }
}

fn an_unassigned_pick_for_a_robot_that_does_not_announce(declared: bool) {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    if declared {
        declare_pallet(&mut core, None);
    }
    steps_order(&mut core, "MES-UNBOUND-RF", vec![(Pick, "P-RACK")]);
    let robot = Uuid::new_v4();
    let alarm_up = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == ROBOT_PIO_MISSING_CODE)
    };
    let booted = || on_boot(rf_loader(robot, 0.0), "b1", Some("b1"));

    let early = core.begin_tick(&[booted()]);
    core.finish_tick();
    assert!(early.dispatches.is_empty(), "{early:?}");
    assert!(!alarm_up(&core), "no alarm before the announcement is due");

    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    let late = core.begin_tick(&[booted()]);
    core.finish_tick();
    assert!(late.dispatches.is_empty(), "{late:?}");
    assert!(alarm_up(&core), "named once it has not announced in time");

    let said = handed_over(
        rf_loader(robot, 0.0),
        CONTRACT_VERSION,
        &[capability::LOAD_HANDLING, capability::PIO_RF],
    );
    let next = core.begin_tick(&[said]);
    core.finish_tick();
    assert_eq!(next.dispatches.len(), 1, "{next:?}");
    assert!(!alarm_up(&core), "gone once the robot is given the work");
}

/// A robot that has not announced stands no PIO alarm for an unassigned pick
/// another robot that announced the module takes.
#[test]
fn an_unassigned_pick_goes_to_a_robot_that_announced_the_module_with_no_alarm() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-UNBOUND-OTHER", vec![(Pick, "P-RACK")]);
    let [silent, other] = [(); 2].map(|()| Uuid::new_v4());
    let inputs = || {
        [
            on_boot(rf_loader(silent, 0.0), "b1", Some("b1")),
            handed_over(
                rf_loader(other, 0.0),
                CONTRACT_VERSION,
                &[capability::LOAD_HANDLING, capability::PIO_RF],
            ),
        ]
    };
    core.begin_tick(&inputs());
    core.finish_tick();
    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    let tick = core.begin_tick(&inputs());
    core.finish_tick();
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == ROBOT_PIO_MISSING_CODE)
    );
    let sent: Vec<Uuid> = tick.dispatches.iter().map(|d| d.robot_id).collect();
    assert!(!sent.contains(&silent), "{sent:?}");
    assert_eq!(sent, [other]);
}

/// An unassigned pick another robot could take, if only it were free, is not
/// held for a robot that has not announced: the work waits for that robot and
/// stands no PIO alarm. The alarm of a pick held for the silent robot alone
/// goes down once such a robot comes.
#[test]
fn the_pio_alarm_of_an_unassigned_pick_goes_down_when_another_robot_could_take_it() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-UNBOUND-BUSY", vec![(Pick, "P-RACK")]);
    let [silent, other] = [(); 2].map(|()| Uuid::new_v4());
    let alarm_up = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == ROBOT_PIO_MISSING_CODE)
    };
    let booted = || on_boot(rf_loader(silent, 0.0), "b1", Some("b1"));
    let busy = || {
        let mut robot = handed_over(
            rf_loader(other, 20.0),
            CONTRACT_VERSION,
            &[capability::LOAD_HANDLING, capability::PIO_RF],
        );
        robot.available = false;
        robot
    };
    core.begin_tick(&[booted()]);
    core.finish_tick();
    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    core.begin_tick(&[booted()]);
    core.finish_tick();
    assert!(alarm_up(&core), "held for the silent robot alone");

    let tick = core.begin_tick(&[booted(), busy()]);
    core.finish_tick();
    assert!(tick.dispatches.is_empty(), "{tick:?}");
    assert!(!alarm_up(&core), "another robot could take it");
}

/// A robot the site has switched off is no robot the work could go to: it does
/// not take the PIO alarm of an unassigned pick down, whatever it has fitted.
#[test]
fn the_pio_alarm_of_an_unassigned_pick_stands_while_the_only_other_robot_is_out_of_service() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-UNBOUND-OFF", vec![(Pick, "P-RACK")]);
    let [silent, off] = [(); 2].map(|()| Uuid::new_v4());
    let off_id = off.to_string();
    core.set_overrides(Overrides::from_wire([("robot", off_id.as_str(), false)]));
    let alarm_up = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == ROBOT_PIO_MISSING_CODE)
    };
    let booted = || on_boot(rf_loader(silent, 0.0), "b1", Some("b1"));
    let switched_off = || {
        handed_over(
            rf_loader(off, 20.0),
            CONTRACT_VERSION,
            &[capability::LOAD_HANDLING, capability::PIO_RF],
        )
    };
    core.begin_tick(&[booted()]);
    core.finish_tick();
    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    core.begin_tick(&[booted()]);
    core.finish_tick();
    assert!(alarm_up(&core), "held for the silent robot alone");

    let tick = core.begin_tick(&[booted(), switched_off()]);
    core.finish_tick();
    assert!(tick.dispatches.is_empty(), "{tick:?}");
    assert!(alarm_up(&core), "the other robot is out of service");
}

/// A robot that names its boot and has not announced it within the grace
/// stands the not-announced alarm, which goes down once it announces.
#[test]
fn a_robot_that_does_not_announce_its_boot_in_time_stands_an_alarm() {
    let robot = Uuid::new_v4();
    let booted = || on_boot(input(robot, 0.0, 0.0, true), "b1", Some("b1"));
    let mut core = core_with_world();
    core.begin_tick(&[booted()]);
    core.finish_tick();
    assert!(standing(&core, ROBOT_NOT_ANNOUNCED_CODE, robot).is_none());

    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    core.begin_tick(&[booted()]);
    core.finish_tick();
    assert!(standing(&core, ROBOT_NOT_ANNOUNCED_CODE, robot).is_some());

    core.begin_tick(&[handed_over(
        input(robot, 0.0, 0.0, true),
        CONTRACT_VERSION,
        &[],
    )]);
    core.finish_tick();
    assert!(standing(&core, ROBOT_NOT_ANNOUNCED_CODE, robot).is_none());
}

/// A robot that rebooted and still holds the announcement of its last boot
/// has not announced this one: the alarm stands for it as well, and the fitted
/// capabilities of the old announcement are not counted on meanwhile.
#[test]
fn a_robot_that_rebooted_and_announced_only_its_old_boot_stands_the_alarm() {
    let robot = Uuid::new_v4();
    let rebooted = || {
        let mut robot = handed_over(
            rf_loader(robot, 0.0),
            CONTRACT_VERSION,
            &[capability::LOAD_HANDLING, capability::PIO_RF],
        );
        robot.handover.report.boot_id = Some("b2".into());
        robot
    };
    let mut core = core_with_world();
    core.begin_tick(&[rebooted()]);
    core.finish_tick();
    assert!(standing(&core, ROBOT_NOT_ANNOUNCED_CODE, robot).is_none());
    core.clock.advance(ANNOUNCE_GRACE_MS).unwrap();
    core.begin_tick(&[rebooted()]);
    core.finish_tick();
    assert!(standing(&core, ROBOT_NOT_ANNOUNCED_CODE, robot).is_some());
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
            .map(|a| {
                let named = ["holders", "orders", "order_count"].map(|p| a.params[p].clone());
                (named.join(" "), a.recovery)
            })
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
        Some(("R-2 MES-BI 1".to_owned(), AlarmRecovery::Auto)),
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
    /// The idle robot broke this very work off just now.
    BrokeOffNow,
    /// It did so before, and has waited since.
    BrokeOffBefore,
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
    let now = core.clock.sim_time_ms();
    let since = if case == Case::Early { now } else { 0 };
    core.unpushed.insert(idle);
    core.node_waits.insert(
        driver,
        NodeWait {
            node: "M".to_owned(),
            holders: vec![idle],
            kind: WaitKind::Node,
        },
    );
    core.node_wait_since.insert(
        driver,
        (crate::fleet_core::WaitedFor::Node("M".to_owned()), since),
    );
    core.no_way_round.insert(driver);
    match case {
        Case::Laden => {
            core.laden.insert(driver);
        }
        Case::Named => {
            let mission = core.mission_of_task(task).expect("a mission");
            core.named_missions.insert(mission);
        }
        Case::BrokeOffNow => core.broke_off_at(idle, now),
        Case::BrokeOffBefore => core.broke_off_at(idle, 0),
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
    let mut d = core.begin_tick(&[
        RobotInput {
            task_events: vec![let_go],
            reported_executing: None,
            ..input(driver, 0.0, 0.0, true)
        },
        at_m(true),
    ]);
    if case == Case::BrokeOffBefore {
        assert!(d.dispatches.is_empty(), "offered to the other first");
        core.clock
            .advance(crate::fleet_core::WAIT_RETRY_MS)
            .unwrap();
        d = core.begin_tick(&[input(driver, 0.0, 0.0, true), at_m(true)]);
    }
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
/// one the idle robot cannot do, or broke off just now, and one within the
/// limit wait instead. See ADR-104.
#[test]
fn a_drive_held_behind_an_idle_robot_with_nowhere_to_go_is_taken_back() {
    for case in [Case::Taken, Case::BrokeOffBefore] {
        let (sent, idle) = take_back_case(case).expect("taken back");
        assert_eq!(sent, [(idle, true)], "the idle robot takes the drive");
    }
    for case in [
        Case::Laden,
        Case::Named,
        Case::Unable,
        Case::Early,
        Case::BrokeOffNow,
    ] {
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
    core.reroutes.insert(task, off_at(&["M"]));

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

/// A payload the fleet does not know of holds the robot back from work no
/// one pinned to it, and its handover says why. A drop pinned to it says the
/// upstream knows the payload is aboard; the sensor agreeing, it goes out.
#[test]
fn a_payload_the_fleet_does_not_know_holds_the_robot_back() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let at = || handed_over(sensing(robot, 0.0, Some(true)), CONTRACT_VERSION, &[]);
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
                aside: false,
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
            .filter(|row| row.kind == super::super::restart_state::OWN_MOVE)
            .all(|row| row.robot_id != charging && row.robot_id != waiting),
        "nor are they written back"
    );
}

/// A robot of which nothing is heard any more, on a move of the fleet's own or on its way to
/// charge, holds a world swap and a stop for as long as it is on the roster. Taken off, it is
/// waited for no longer, and its charger is free for another.
#[test]
fn own_moves_of_a_robot_taken_off_the_roster_unheard_are_let_go() {
    for listed_still in [true, false] {
        let (charging, moved) = (Uuid::new_v4(), Uuid::new_v4());
        let mut core = charge_core();
        core.begin_tick(&[charge_input(charging, 0.0, 0.0, true, 0.2, vec![])]);
        assert!(core.charge_assignments.contains_key(&charging));
        let to_b = |task| ParkMove {
            task,
            node: "B".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        };
        core.wait_moves.insert(moved, to_b(Uuid::new_v4()));
        core.begin_stop(false);
        let quiet = |robot| RobotInput {
            silent: true,
            ..input(robot, 0.0, 0.0, false)
        };
        let robots = [quiet(charging), quiet(moved)];
        // A robot taken off may still have its channel, or none any more.
        let inputs = if listed_still { &robots[..] } else { &[] };
        core.begin_tick(&robots);
        core.finish_tick();
        assert_eq!(core.swap_blockers().charging, [charging]);
        assert_eq!(core.swap_blockers().parking, [moved]);

        core.robot_taken_off(charging, 0);
        core.robot_taken_off(moved, 0);
        for _ in 0..2 {
            core.begin_tick(inputs);
            core.finish_tick();
        }
        assert!(core.swap_blockers().is_empty(), "{listed_still}");
        assert!(core.stop_drained(), "{listed_still}");
        assert!(core.charge_assignments.is_empty(), "{listed_still}");
        assert!(core.unheard_ways.is_empty(), "{listed_still}");
    }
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
    forget_route(&mut core, task);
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

/// A Resume lost on its way to a robot that drives by releases is sent
/// again on the next tick. See ADR-103.
#[test]
fn a_lost_resume_to_a_robot_driving_by_releases_is_sent_again() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = held_for_want_of_a_route(robot);
    // Found again with its route kept: taken back as recorded, no call off.
    core.find_task_mut(task)
        .unwrap()
        .record_route(route.clone());
    let mut found = handed_over(driving(robot, x_of(&route[0]), task), CONTRACT_VERSION, &[]);
    found.paused = true;
    found.route_next = Some(1);
    found.release = Some(ReleaseHeld::dispatched(0));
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

/// What a robot that is heard says of its work needs no long wait: the window a
/// person sets for robots not heard since a restart, longer or shorter, leaves
/// the end of work a robot came back without where it was.
#[test]
fn the_restart_window_leaves_work_a_heard_robot_came_back_without() {
    for restart_window_ms in [200, 1_800_000] {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.set_restart_claim_window_ms(restart_window_ms);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[full_fidelity(robot, 0.0)]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let back = [back_without(robot, task, 0.0)];
        assert!(released_over(&mut core, 2, &back).is_empty());
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "{restart_window_ms}: inside the window the work waits"
        );
        assert_eq!(
            released_over(&mut core, 8, &back),
            vec![(robot, task)],
            "{restart_window_ms}"
        );
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
    }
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
    let d1 = core.begin_tick(&[handed_over(
        full_fidelity(robot, 0.0),
        CONTRACT_VERSION,
        &[],
    )]);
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
    core.begin_tick(&[handed_over(
        full_fidelity(robot, 0.0),
        CONTRACT_VERSION,
        &[],
    )]);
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
    let d1 = core.begin_tick(&[handed_over(
        full_fidelity(robot, 0.0),
        CONTRACT_VERSION,
        &[],
    )]);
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

/// The window is one a person may change while it runs: restored work waits by
/// the window as it is now, counted from when the wait began.
#[test]
fn a_claim_window_changed_while_it_runs_is_followed_by_restored_work() {
    let others = [input(Uuid::new_v4(), 0.0, 0.0, false)];

    let (mut core, _task) = restored_with_a_bound_mission(Uuid::new_v4());
    tick_n(&mut core, 3, &others);
    core.set_restart_claim_window_ms(10_000);
    tick_n(&mut core, 10, &others);
    assert_eq!(
        core.missions()[0].state(),
        MissionState::Running,
        "a longer window holds past the old end"
    );
    core.set_restart_claim_window_ms(1_000);
    tick_n(&mut core, 1, &others);
    assert_eq!(
        core.missions()[0].state(),
        MissionState::Failed,
        "a window already over by the new length ends the wait"
    );
}

/// The fleet's own moves read back by a restart wait by the window as it is now
/// too.
#[test]
fn a_claim_window_changed_while_it_runs_is_followed_by_restored_own_moves() {
    let robot = Uuid::new_v4();
    let mut before = charge_core();
    before.wait_moves.insert(
        robot,
        ParkMove {
            task: Uuid::new_v4(),
            node: "B".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    let mut core = charge_core();
    core.set_restart_claim_window_ms(5 * DEFAULT_TICK_DT_MS);
    core.restore(through_the_ledger(&before, &[]));
    let others = [input(Uuid::new_v4(), 10.0, 0.0, false)];

    tick_n(&mut core, 2, &others);
    core.set_restart_claim_window_ms(100 * DEFAULT_TICK_DT_MS);
    tick_n(&mut core, 10, &others);
    assert!(
        core.wait_moves.contains_key(&robot),
        "a longer window holds past the old end"
    );
    core.set_restart_claim_window_ms(5 * DEFAULT_TICK_DT_MS);
    tick_n(&mut core, 1, &others);
    assert!(
        !core.wait_moves.contains_key(&robot),
        "a window already over by the new length lets the move go"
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

/// A robot's word that it let restored work go for the fleet's cancel is its claim to it.
/// The work goes out again once the robot can take it, however long a person leaves it
/// standing: the claim window is for work no robot speaks of.
#[test]
fn restored_work_its_robot_let_go_for_a_cancel_waits_for_it_past_the_claim_window() {
    for cancel in ["sent round", "taken back", "giving way"] {
        let robot = Uuid::new_v4();
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-LET-GO");
        let work = before
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        before.confirm_dispatch(work, robot);
        before.finish_tick();
        match cancel {
            "sent round" => drop(before.reroute_cancels.insert(work, BTreeSet::new())),
            "taken back" => drop(before.take_backs.insert(work, robot)),
            _ => {
                let (node, off) = ("A".to_owned(), BTreeSet::new());
                before.yield_cancels.insert(work, GiveWay { node, off });
            }
        }

        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &[]));
        let attempt = core.find_task_mut(work).unwrap().attempt();
        let stands = input(robot, 0.0, 0.0, false);
        core.begin_tick(&[RobotInput {
            task_events: vec![RobotTaskEvent::TaskFailed {
                robot_id: robot,
                task_id: work,
                attempt,
                error: probe_fleet_interface::CANCELLED.to_owned(),
                door: None,
                handshake: None,
            }],
            ..stands.clone()
        }]);
        core.finish_tick();
        tick_n(&mut core, 20, std::slice::from_ref(&stands));
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "{cancel}"
        );

        // A move aside ends first, and the work follows it.
        let mut sent = Vec::new();
        for _ in 0..4 {
            let free = [input(robot, 0.0, 0.0, true)];
            for d in core.begin_tick(&free).dispatches {
                core.confirm_dispatch(d.task_uuid, robot);
                sent.push(d.task_uuid);
            }
            core.wait_moves.remove(&robot);
            core.finish_tick();
        }
        assert!(sent.contains(&work), "{cancel}: {sent:?}");
    }
}

/// The binding of a robot that says its own work is not kept, and one that let the work go
/// while no fleet ran says nothing of being on it. Its answer says whose the work is: the
/// payload is aboard it, so no other robot drives to where that goes.
#[test]
fn a_payloads_drive_let_go_unheard_goes_out_again_to_the_robot_that_carries_it() {
    let (mut before, _host, carrier, delivery) = transport_past_the_pickup();
    before.reroute_cancels.insert(delivery, BTreeSet::new());
    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, &[full_fidelity(carrier, 10.0)]));
    assert_eq!(core.robot_of_task(delivery), None, "not kept");
    let attempt = core.find_task_mut(delivery).unwrap().attempt();
    let mut stands = full_fidelity(carrier, 10.0);
    stands.available = false;
    let other = input(Uuid::new_v4(), 10.0, 0.0, true);
    let mut answers = stands.clone();
    answers.task_events = vec![RobotTaskEvent::TaskFailed {
        robot_id: carrier,
        task_id: delivery,
        attempt,
        error: probe_fleet_interface::CANCELLED.to_owned(),
        door: None,
        handshake: None,
    }];
    let mut sent = core.begin_tick(&[answers, other.clone()]).dispatches;
    core.finish_tick();
    for _ in 0..20 {
        sent.extend(core.begin_tick(&[stands.clone(), other.clone()]).dispatches);
        core.finish_tick();
    }
    assert!(sent.iter().all(|d| d.task_uuid != delivery), "{sent:?}");
    assert_eq!(core.missions()[0].state(), MissionState::Running);
    assert!(core.held().is_empty(), "nobody has to see to it");
    let back = core.begin_tick(&[full_fidelity(carrier, 10.0), other]);
    let to: Vec<Uuid> = back
        .dispatches
        .iter()
        .filter(|d| d.task_uuid == delivery)
        .map(|d| d.robot_id)
        .collect();
    assert_eq!(to, [carrier]);
}

/// The fleet that took a robot's answer is gone before the work went out again. The
/// robot has nothing more to say of it: the ledger says whose the work is, and that its
/// robot is heard is its claim, so no other robot drives to where the payload goes.
#[test]
fn a_payloads_drive_let_go_before_a_restart_goes_out_again_to_the_robot_that_carries_it() {
    for full in [true, false] {
        for giving_way in [false, true] {
            let case = format!("full fidelity {full}, giving way {giving_way}");
            let (mut before, _host, carrier, delivery) = transport_past_the_pickup();
            if giving_way {
                let (node, off) = ("M".to_owned(), BTreeSet::new());
                before.yield_cancels.insert(delivery, GiveWay { node, off });
            } else {
                before.reroute_cancels.insert(delivery, BTreeSet::new());
            }
            let free = if full {
                full_fidelity(carrier, 10.0)
            } else {
                input(carrier, 10.0, 0.0, true)
            };
            let mut answers = free.clone();
            answers.available = false;
            answers.task_events = vec![RobotTaskEvent::TaskFailed {
                robot_id: carrier,
                task_id: delivery,
                attempt: before.find_task_mut(delivery).unwrap().attempt(),
                error: probe_fleet_interface::CANCELLED.to_owned(),
                door: None,
                handshake: None,
            }];
            before.begin_tick(std::slice::from_ref(&answers));
            before.finish_tick();

            let mut core = core_with_world();
            core.set_claim_window_ms(1_000);
            core.restore(through_the_ledger(&before, std::slice::from_ref(&answers)));
            let other = input(Uuid::new_v4(), 10.0, 0.0, true);
            let mut sent = Vec::new();
            for _ in 0..20 {
                // Its last answer comes again with every report.
                sent.extend(
                    core.begin_tick(&[answers.clone(), other.clone()])
                        .dispatches,
                );
                core.finish_tick();
            }
            let again = |d: &&crate::DispatchIntent| d.task_uuid == delivery;
            assert_eq!(sent.iter().filter(again).count(), 0, "{case}: {sent:?}");
            assert_eq!(core.missions()[0].state(), MissionState::Running, "{case}");
            assert!(core.held().is_empty(), "{case}: nobody has to see to it");
            // A move aside ends first, and the work follows it.
            let mut to = Vec::new();
            for _ in 0..4 {
                for d in core.begin_tick(&[free.clone(), other.clone()]).dispatches {
                    core.confirm_dispatch(d.task_uuid, d.robot_id);
                    to.extend((d.task_uuid == delivery).then_some(d.robot_id));
                }
                core.wait_moves.remove(&carrier);
                core.finish_tick();
            }
            assert_eq!(to, [carrier], "{case}");
        }
    }
}

/// Robot and fleet went down together. The robot still knows the mission and the leg it
/// finished, not the one it was on: that says nothing of the drive that was out, which
/// would stand as sent for good. A person sees to the payload.
#[test]
fn a_drive_a_robot_forgot_in_the_restart_is_not_claimed_by_its_mission() {
    let (before, _host, carrier, delivery) = transport_past_the_pickup();
    let mut back = full_fidelity(carrier, 15.0);
    back.reported_mission = Some(before.missions()[0].id().as_uuid());
    back.reported_completed = before.missions()[0]
        .dag()
        .tasks()
        .iter()
        .map(|t| t.id().as_uuid())
        .filter(|t| *t != delivery)
        .collect();
    // A late copy of the news that the leg before ended says no more.
    back.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: carrier,
        task_id: back.reported_completed[0],
    }];
    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, std::slice::from_ref(&back)));
    tick_n(&mut core, 20, &[back]);
    assert_eq!(core.held().len(), 1, "a person sees to the payload");
}

/// The carrier of a payload is not back when the claim window closes, as after a power
/// cut: the ledger says whose the work is, so it is held for a person, not failed.
#[test]
fn a_payloads_drive_whose_robot_is_not_back_in_time_is_held() {
    let (before, _host, carrier, _) = transport_past_the_pickup();
    let mut unheard = full_fidelity(carrier, 15.0);
    unheard.heard = false;
    unheard.available = false;
    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, std::slice::from_ref(&unheard)));
    tick_n(&mut core, 20, &[unheard]);
    assert_eq!(core.held().len(), 1, "a person sees to the payload");
}

/// A robot that lists what it finished, and names no mission, says whose the work is as
/// well: the payload a person puts on it where it stands goes with that robot.
#[test]
fn the_leg_after_one_listed_as_finished_goes_to_the_robot_that_finished_it() {
    let (carrier, other) = (Uuid::new_v4(), Uuid::new_v4());
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host));
    core.submit_order(transport_order(), "MES-UNHEARD").unwrap();
    let first = core
        .begin_tick(&[input(carrier, 0.0, 0.0, true)])
        .dispatches[0]
        .task_uuid;
    core.dispatch_unanswered(first, carrier);
    core.finish_tick();
    let mut done = input(carrier, 10.0, 0.0, false);
    done.reported_completed = vec![first];
    let sent = core
        .begin_tick(&[done, input(other, 10.0, 0.0, true)])
        .dispatches;
    assert!(sent.iter().all(|d| d.robot_id != other), "{sent:?}");
    let mission = core.missions()[0].id();
    assert_eq!(core.mission_robot.get(&mission), Some(&carrier));
}

/// The fleet called the task off itself and has no note of it: the run that did is gone,
/// or this one could not tell the robot the rest of its way. The work is still wanted, so
/// it goes out again, and to the robot that carries the payload.
#[test]
fn work_the_fleet_called_off_and_forgot_goes_out_again() {
    use probe_fleet_interface::{CANCELLED, ROUTE_UNKNOWN};
    for error in [ROUTE_UNKNOWN, CANCELLED] {
        let (before, _host, carrier, delivery) = transport_past_the_pickup();
        let free = input(carrier, 10.0, 0.0, true);
        let mut core = core_with_world();
        core.restore(through_the_ledger(&before, std::slice::from_ref(&free)));
        let mut told = free.clone();
        told.available = false;
        told.task_events = vec![RobotTaskEvent::TaskFailed {
            robot_id: carrier,
            task_id: delivery,
            attempt: core.find_task_mut(delivery).unwrap().attempt(),
            error: error.to_owned(),
            door: None,
            handshake: None,
        }];
        let other = input(Uuid::new_v4(), 10.0, 0.0, true);
        core.begin_tick(&[told, other.clone()]);
        core.finish_tick();
        assert_eq!(core.missions()[0].state(), MissionState::Running, "{error}");
        let to: Vec<Uuid> = core
            .begin_tick(&[free, other])
            .dispatches
            .iter()
            .filter(|d| d.task_uuid == delivery)
            .map(|d| d.robot_id)
            .collect();
        assert_eq!(to, [carrier], "{error}");
    }
}

/// Nothing of the work was done when its robot let the first drive go, so after a restart
/// any robot may do it: it does not wait, unsaid, for one that may never come back.
#[test]
fn a_first_drive_let_go_before_a_restart_waits_for_no_robot() {
    let robot = Uuid::new_v4();
    let mut before = core_with_world();
    let _host = with_upstream(&mut before, "MES-FIRST");
    let work = before
        .begin_tick(&[input(robot, 0.0, 0.0, true)])
        .dispatches[0]
        .task_uuid;
    before.confirm_dispatch(work, robot);
    before.finish_tick();
    before.reroute_cancels.insert(work, BTreeSet::new());
    let mut answers = input(robot, 0.0, 0.0, false);
    answers.task_events = vec![RobotTaskEvent::TaskFailed {
        robot_id: robot,
        task_id: work,
        attempt: before.find_task_mut(work).unwrap().attempt(),
        error: probe_fleet_interface::CANCELLED.to_owned(),
        door: None,
        handshake: None,
    }];
    before.begin_tick(std::slice::from_ref(&answers));
    before.finish_tick();

    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, std::slice::from_ref(&answers)));
    let mut unheard = input(robot, 0.0, 0.0, false);
    unheard.heard = false;
    let other = Uuid::new_v4();
    let sent = core
        .begin_tick(&[unheard, input(other, 0.0, 0.0, true)])
        .dispatches;
    let to: Vec<Uuid> = sent.iter().map(|d| d.robot_id).collect();
    assert_eq!(to, [other]);
}

/// A dispatch whose robot had yet to answer when the fleet went down may be on that robot:
/// no other robot is sent the same work before it is heard.
#[test]
fn a_dispatch_awaiting_its_answer_is_kept_for_its_robot_over_a_restart() {
    let robot = Uuid::new_v4();
    let mut before = core_with_world();
    let _host = with_upstream(&mut before, "MES-AWAITED");
    let work = before
        .begin_tick(&[input(robot, 0.0, 0.0, true)])
        .dispatches[0]
        .task_uuid;
    before.finish_tick();
    before.set_awaited_answers([(work, robot)].into());

    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, &[]));
    let mut unheard = input(robot, 0.0, 0.0, false);
    unheard.heard = false;
    let other = input(Uuid::new_v4(), 0.0, 0.0, true);
    for _ in 0..5 {
        let sent = core
            .begin_tick(&[unheard.clone(), other.clone()])
            .dispatches;
        core.finish_tick();
        assert!(sent.is_empty(), "{sent:?}");
    }
    let mut on_it = input(robot, 0.0, 0.0, false);
    on_it.reported_task = Some(work);
    on_it.reported_executing = Some(work);
    let sent = core.begin_tick(&[on_it, other]).dispatches;
    assert!(sent.is_empty(), "{sent:?}");
    assert_eq!(core.robot_of_task(work), Some(robot));
}

/// The fleet goes down again before the robot of a cancel is heard: why it was sent is
/// still known, whatever the robot tells of its work.
#[test]
fn why_a_task_was_cancelled_is_known_after_two_restarts() {
    for full in [true, false] {
        let (mut before, _host, carrier, delivery) = transport_past_the_pickup();
        let mut off = off_at(&["A"]);
        off.insert(off_link("M", "A"));
        before.reroute_cancels.insert(delivery, off.clone());
        let mut robot = if full {
            full_fidelity(carrier, 10.0)
        } else {
            input(carrier, 10.0, 0.0, true)
        };
        robot.heard = false;
        robot.available = false;
        let robot = std::slice::from_ref(&robot);
        let mut between = core_with_world();
        between.restore(through_the_ledger(&before, robot));
        between.begin_tick(robot);
        between.finish_tick();
        let mut core = core_with_world();
        core.restore(through_the_ledger(&between, robot));
        assert_eq!(core.reroute_cancels.get(&delivery), Some(&off), "{full}");
    }
}

/// Where a robot that gives way goes, and the nodes and links its move keeps off, are known
/// after a restart that comes before its answer.
#[test]
fn what_a_robot_giving_way_keeps_off_is_known_after_a_restart() {
    let (mut before, _host, carrier, delivery) = transport_past_the_pickup();
    let mut off = off_at(&["B"]);
    off.insert(off_link("M", "B"));
    let way = GiveWay {
        node: "A".to_owned(),
        off,
    };
    before.yield_cancels.insert(delivery, way.clone());
    let robot = [full_fidelity(carrier, 10.0)];
    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, &robot));
    assert_eq!(core.yield_cancels.get(&delivery), Some(&way));
}

/// Another robot's word on a task is no claim to the mission of the robot it is bound to.
#[test]
fn only_the_bound_robots_word_claims_its_work() {
    let (before, _host, carrier, delivery) = transport_past_the_pickup();
    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, &[full_fidelity(carrier, 15.0)]));
    let mission = core.missions()[0].id();
    let attempt = core.find_task_mut(delivery).unwrap().attempt();
    core.goes_again(Uuid::new_v4(), delivery);
    assert_eq!(core.find_task_mut(delivery).unwrap().attempt(), attempt);
    assert_eq!(core.mission_robot.get(&mission), Some(&carrier));
    let watched = core.unclaimed.as_ref().unwrap();
    assert!(watched.missions.contains_key(&mission));
}

/// How a robot's task ended while no fleet ran says whose the work is, as its being on it
/// would: a payload's failed drive is held with the robot that carries it.
#[test]
fn a_payloads_drive_that_failed_while_no_fleet_ran_is_held() {
    let (before, _host, carrier, delivery) = transport_past_the_pickup();
    let back = full_fidelity(carrier, 15.0);
    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, std::slice::from_ref(&back)));
    let mut failed = back.clone();
    failed.task_events = vec![RobotTaskEvent::TaskFailed {
        robot_id: carrier,
        task_id: delivery,
        attempt: core.find_task_mut(delivery).unwrap().attempt(),
        error: "MOTOR".to_owned(),
        door: None,
        handshake: None,
    }];
    core.begin_tick(&[failed]);
    core.finish_tick();
    assert_eq!(core.held().len(), 1, "a person sees to the payload");
}

/// The next leg of a mission follows the robot that finished the last one, though the
/// fleet that sent it is gone and the robot names no mission.
#[test]
fn the_leg_after_one_finished_unheard_goes_to_the_robot_that_finished_it() {
    let robot = Uuid::new_v4();
    let mut before = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    before.set_host(Box::new(host));
    before.submit_order(transport_order(), "MES-LEG").unwrap();
    let first = before.begin_tick(&[full_fidelity(robot, 0.0)]).dispatches[0].task_uuid;
    before.confirm_dispatch(first, robot);
    before.finish_tick();

    let stands = full_fidelity(robot, 10.0);
    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, std::slice::from_ref(&stands)));
    let mut done = stands.clone();
    done.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: first,
    }];
    let other = input(Uuid::new_v4(), 10.0, 0.0, true);
    let to: Vec<Uuid> = core
        .begin_tick(&[other, done])
        .dispatches
        .iter()
        .map(|d| d.robot_id)
        .collect();
    assert_eq!(to, [robot]);
}

/// An answer that comes on the very tick the claim window closes is still in time.
#[test]
fn an_answer_on_the_last_tick_of_the_claim_window_is_in_time() {
    let mut in_time = 0;
    for silent in 0..20 {
        let (mut before, _host, carrier, delivery) = transport_past_the_pickup();
        before.reroute_cancels.insert(delivery, BTreeSet::new());
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &[]));
        let mut stands = input(carrier, 10.0, 0.0, false);
        tick_n(&mut core, silent, std::slice::from_ref(&stands));
        if core.missions()[0].state() != MissionState::Running || !core.held().is_empty() {
            break;
        }
        stands.task_events = vec![RobotTaskEvent::TaskFailed {
            robot_id: carrier,
            task_id: delivery,
            attempt: core.find_task_mut(delivery).unwrap().attempt(),
            error: probe_fleet_interface::CANCELLED.to_owned(),
            door: None,
            handshake: None,
        }];
        tick_n(&mut core, 1, std::slice::from_ref(&stands));
        assert!(core.held().is_empty(), "after {silent} silent ticks");
        in_time += 1;
    }
    assert!((1..20).contains(&in_time), "the window closed: {in_time}");
}

/// The robot that let a payload's drive go never comes back: a person has to see to the
/// payload, and no other robot is sent for it.
#[test]
fn a_payloads_drive_let_go_before_a_restart_is_held_when_its_robot_never_comes_back() {
    let (mut before, _host, carrier, delivery) = transport_past_the_pickup();
    before.reroute_cancels.insert(delivery, BTreeSet::new());
    let mut answers = full_fidelity(carrier, 10.0);
    answers.available = false;
    answers.task_events = vec![RobotTaskEvent::TaskFailed {
        robot_id: carrier,
        task_id: delivery,
        attempt: before.find_task_mut(delivery).unwrap().attempt(),
        error: probe_fleet_interface::CANCELLED.to_owned(),
        door: None,
        handshake: None,
    }];
    before.begin_tick(std::slice::from_ref(&answers));
    before.finish_tick();

    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, std::slice::from_ref(&answers)));
    let mut unheard = full_fidelity(carrier, 10.0);
    unheard.heard = false;
    unheard.available = false;
    let other = input(Uuid::new_v4(), 10.0, 0.0, true);
    let mut sent = Vec::new();
    for _ in 0..20 {
        sent.extend(
            core.begin_tick(&[unheard.clone(), other.clone()])
                .dispatches,
        );
        core.finish_tick();
    }
    assert!(sent.iter().all(|d| d.task_uuid != delivery), "{sent:?}");
    assert_eq!(core.held().len(), 1, "a person sees to the payload");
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
    // A row written before the ledger kept whose the work is.
    let mut row = through_the_ledger(&before, &[ff_input]);
    row.mission_robot.clear();
    core.restore(row);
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

/// A robot that finished its pick while no fleet ran says so in its first report, before
/// this run knows whose the work is. The payload aboard is the work's own.
#[test]
fn a_pick_done_while_no_fleet_ran_is_no_payload_the_fleet_does_not_know() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let at = |load: bool| {
        let mut at = sensing(robot, 10.0, Some(load));
        at.capabilities.add(capability::FULL_FIDELITY_STATE);
        at
    };
    let mut before = core_with_world();
    let _host = steps_order(&mut before, "MES-PD", vec![(Pick, "M"), (Drop, "B")]);
    let mut done = Vec::new();
    let pick = loop {
        let mut free = at(false);
        free.reported_completed.clone_from(&done);
        let sent = before.begin_tick(&[free]).dispatches.remove(0);
        before.confirm_dispatch(sent.task_uuid, robot);
        before.finish_tick();
        if sent.spec.task_type == "pick" {
            break sent.task_uuid;
        }
        done.push(sent.task_uuid);
    };
    let mission = before.missions()[0].id();

    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, &[at(false)]));
    // A row written before the ledger kept whose the work is.
    core.mission_robot.remove(&mission);
    done.push(pick);
    for tick in 0..3 {
        let mut back = at(true);
        back.reported_mission = Some(mission.as_uuid());
        back.reported_completed.clone_from(&done);
        core.begin_tick(&[back]);
        core.finish_tick();
        let alarm = standing(&core, PAYLOAD_MISMATCH_CODE, robot);
        assert!(alarm.is_none(), "tick {tick}: {alarm:?}");
    }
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
        withdrawals: vec![HostWithdrawal::new("MES-GONE", "")],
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
    core.on_its_last_try();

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
    declare_pallet(&mut before, Some(10));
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
            probe_fleet_interface::CONTRACT_VERSION + 1,
            &[],
        ),
        // Past the edge of the zone the other stands in.
        handed_over(input(current, 6.0, 0.0, true), CONTRACT_VERSION, &[]),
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
        (probe_fleet_interface::CONTRACT_VERSION + 1).to_string()
    );
    assert!(standing(&core, CONTRACT_UNSUPPORTED_CODE, current).is_none());

    let updated = handed_over(input(newer, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
    core.begin_tick(&[updated]);
    assert!(standing(&core, CONTRACT_UNSUPPORTED_CODE, newer).is_none());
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

/// Whether the network holds every node of a robot's route is judged as the
/// route is stored, new or in place of another, and again when the world is
/// replaced or exchanged for a reserved one; it goes with the route. One of
/// its nodes switched off is on the network still.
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
            .traffic_requests(
                std::slice::from_ref(&at),
                &progress,
                &crate::fleet_core::NodeHolds::default(),
            )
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
    assert!(judged(&core), "a node of it switched off");
    assert_eq!(
        asked(&core),
        ahead,
        "the zones on its way are where they were"
    );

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

/// A failed install keeps the robot at its service point, out of new work,
/// with an alarm naming the reason; the order stays open for a person.
#[test]
fn a_failed_install_keeps_the_robot_held_with_an_alarm() {
    let (mut core, robot, hold, signals) = held_for_update();
    assert_eq!(signals.len(), 1, "readiness was signalled");

    let failed = UpdateOutcome::Failed("the host agent did not answer".to_owned());
    assert!(core.settle_software_update(robot, "rel-9", hold, failed.clone()));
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
    assert!(core.settle_software_update(robot, "rel-9", hold, failed));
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
            .event_log()
            .events()
            .iter()
            .any(|e| matches!(e, ProbeEvent::TaskFailed { .. })),
        "a cancel to keep off a switched-off link is no failure"
    );
    let because = [("variant", "link"), ("from", "B"), ("to", "C")];
    assert_eq!(
        noted(&core, ROUTE_CHANGED_CODE, robot),
        [alarm_params(because.map(|(k, v)| (k, v.to_owned())))],
        "noted once, as the robot let its drive go"
    );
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

/// A restart reads the hold back from the ledger, and its alarm stands again.
#[test]
fn a_held_order_stands_again_after_a_restart() {
    let (core1, _host, carrier, mission) = held_transport();
    let mut core2 = core_with_world();
    core2.restore(through_the_ledger(&core1, &[]));
    core2.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    assert!(order_alarm_on(&core2, order_alarm::HELD_CODE, mission).is_some());
}

/// After a fleet restart the fleet takes what the robot says it holds as
/// released, numbers on past the number it echoes, and only grows it.
#[test]
fn a_restarted_fleet_takes_up_what_the_robot_holds() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (mission, task) = nav_mission_to("N9");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    core.take_route(robot, task, line_route(10), (0.0, 0.0));

    let mut silent_on_it = releasing(robot, 2.5, 3, task);
    silent_on_it.release = None;
    let verdicts = core.gate_traffic(&[silent_on_it]);
    assert!(
        released(&verdicts, robot).is_empty(),
        "nothing said, nothing taken up"
    );
    assert!(!core.releases.contains_key(&robot));

    let mut holding = releasing(robot, 2.5, 3, task);
    // A number above the index held: the numbers no longer follow the indices.
    holding.release = Some(ReleaseHeld {
        revision: 6,
        until: 4,
        beyond_mm: 0,
    });
    let verdicts = core.gate_traffic(&[holding]);
    assert_eq!(
        released(&verdicts, robot),
        [(7, 9)],
        "numbered past the number held"
    );
}

/// What a person settled about a robot's payload before a late ledger was
/// reached stands over what that ledger still holds, both ways.
#[test]
fn a_late_restore_leaves_what_a_person_settled_since_boot() {
    let (emptied, loaded, untouched) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let mut core = core_with_world();
    core.settle_payload(emptied, false).unwrap();
    core.settle_payload(loaded, true).unwrap();
    core.restore(FleetPersistSnapshot {
        laden: vec![emptied, untouched],
        confirmed_empty: vec![loaded],
        ..FleetPersistSnapshot::default()
    });
    assert_eq!(core.laden, [loaded, untouched].into());
    assert_eq!(core.confirmed_empty, [emptied].into());
}
