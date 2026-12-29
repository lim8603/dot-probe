use super::super::tests::{
    RefusingCharger, cancelled_by_robot, core_on_line, core_with_service_points, core_with_world,
    declare_pallet, input, laden_core, line_world, loader, node, order_state, pinned_steps_order,
    run_dispatches, run_sensed_order, sensing, standing, through_the_ledger, two_way, with_serial,
};
use super::super::{
    AlarmGrade, CHARGE_WAITING_AFTER_MS, CHARGE_WAITING_CODE, DEFAULT_TICK_DT_MS, HostOrderState,
    OrderState, PAYLOAD_MISMATCH_CODE, RobotInput, Uuid,
};
use probe_fleet_interface::RobotTaskEvent;
use probe_host_interface::{HostEndReason, HostSystem};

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

/// With fewer robots than orders, the more urgent order gets the free robot
/// whenever it came in, and of two alike the one received first.
#[test]
fn waiting_orders_go_out_by_urgency_then_as_they_came_in() {
    use probe_host_interface::{HostOrder, OrderPriority};
    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::moving("first", "A"));
    host.submit(HostOrder::moving("low", "A").with_priority(OrderPriority::Low));
    host.submit(HostOrder::moving("second", "A"));
    host.submit(HostOrder::moving("urgent", "A").with_priority(OrderPriority::Urgent));
    host.submit(HostOrder::moving("third", "A"));

    let sent = run_dispatches(&mut core, &[input(Uuid::new_v4(), 10.0, 0.0, true)]);
    let went: Vec<_> = sent
        .iter()
        .filter_map(|d| d.spec.external_id.as_deref())
        .collect();
    assert_eq!(went, ["urgent", "first", "second", "third", "low"]);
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

/// An order that starts by putting a payload down says the payload is aboard. A
/// robot whose sensor reads empty is not sent on it, from the tick the order comes
/// in, known charge or not.
#[test]
fn a_pinned_drop_never_goes_to_a_robot_that_reads_empty() {
    use probe_host_interface::HostStepKind::Drop;
    for (soc, load, goes) in [
        (0.85, false, false),
        (f64::NAN, false, false),
        (0.85, true, true),
        (f64::NAN, true, true),
    ] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world()
            .with_charger(Box::new(probe_charger::StubCharger::new(
                "dock",
                (0.0, 0.0),
                7_000.0,
            )))
            .with_energy_policy(0.3, 0.9);
        pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
        let reads = RobotInput {
            battery: soc,
            battery_said: soc.is_finite(),
            ..sensing(robot, 10.0, Some(load))
        };
        let mut sent = 0;
        for _ in 0..3 {
            sent += core
                .begin_tick(std::slice::from_ref(&reads))
                .dispatches
                .len();
            core.finish_tick();
        }
        let said = format!("charge {soc}, payload {load}");
        assert_eq!(sent > 0, goes, "{said}");
        let mismatch = standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_some();
        assert_eq!(mismatch, !goes, "{said}");
    }
}

/// An order of one step, naming R-1.
fn pinned_step(
    id: &str,
    kind: probe_host_interface::HostStepKind,
    at: &str,
) -> probe_host_interface::HostOrder {
    use probe_host_interface::{HostOrder, HostOrderStep, OrderIntent};
    let intent = OrderIntent::Move {
        destination: at.to_owned(),
        robot: Some("R-1".to_owned()),
    };
    let mut order = HostOrder::from_intent(id, intent);
    order.steps = vec![HostOrderStep::new(kind, at)];
    order
}

/// `orders`, each one step naming R-1, received in this order as H-0, H-1 and on.
fn pinned_handovers(
    core: &mut super::super::FleetCore,
    orders: &[(probe_host_interface::HostStepKind, &str)],
) -> crate::host_queue::QueuedHost {
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    for (i, (kind, at)) in orders.iter().enumerate() {
        host.submit(pinned_step(&format!("H-{i}"), *kind, at));
    }
    host
}

/// The picks and drops R-1 is sent as it does its work, its sensor reading what the
/// last one left; and whether a payload mismatch stood after the tick the orders
/// came in.
fn handovers_run(
    core: &mut super::super::FleetCore,
    robot: Uuid,
    mut aboard: bool,
) -> (Vec<String>, bool) {
    let mut done = Vec::new();
    let mut kinds = Vec::new();
    let mut amiss = false;
    for tick in 0..12 {
        let mut reads = sensing(robot, 0.0, Some(aboard));
        reads.task_events = std::mem::take(&mut done);
        let decision = core.begin_tick(&[reads]);
        amiss |= tick > 0 && standing(core, PAYLOAD_MISMATCH_CODE, robot).is_some();
        for sent in &decision.dispatches {
            core.confirm_dispatch(sent.task_uuid, robot);
            match sent.spec.task_type.as_str() {
                "pick" => aboard = true,
                "drop" => aboard = false,
                _ => {}
            }
            kinds.push(sent.spec.task_type.clone());
            done.push(RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: sent.task_uuid,
            });
        }
        core.finish_tick();
    }
    kinds.retain(|kind| kind != "navigate");
    (kinds, amiss)
}

/// Orders of one pick or drop each can come together. They run as they were
/// received: a pick and then the drop of what it took on, or a drop of what is
/// aboard and then the next pick.
#[test]
fn a_pick_and_a_drop_ordered_together_run_as_received() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    for (orders, aboard, runs) in [
        ([(Pick, "M"), (Drop, "B")], false, ["pick", "drop"]),
        ([(Drop, "B"), (Pick, "M")], true, ["drop", "pick"]),
    ] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world();
        pinned_handovers(&mut core, &orders);
        let (kinds, amiss) = handovers_run(&mut core, robot, aboard);
        assert_eq!(kinds, runs);
        assert!(!amiss, "{runs:?}");
    }
}

/// A drop received before a pick is of a payload that should be aboard already. On an
/// empty robot neither runs: the pick's payload would be put down in its place.
#[test]
fn a_drop_received_first_of_a_payload_not_aboard_stops_both() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    pinned_handovers(&mut core, &[(Drop, "B"), (Pick, "M")]);
    let (kinds, _) = handovers_run(&mut core, robot, false);
    assert!(kinds.is_empty(), "{kinds:?}");
    let alarm = standing(&core, PAYLOAD_MISMATCH_CODE, robot).expect("raised");
    assert_eq!(alarm.params["variant"], "missing");
}

/// A robot low on charge, empty, with a pick and then its drop to do, goes to charge
/// first: the drop's payload is not aboard yet, so it neither keeps the robot from
/// the charger nor goes ahead of the pick. With no charger free, the wait is said.
#[test]
fn a_low_robot_with_a_pick_and_its_drop_to_do_charges_first() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    for load in [Some(false), None] {
        for free in [true, false] {
            let robot = Uuid::new_v4();
            let dock = probe_charger::StubCharger::new("dock", (0.0, 0.0), 7_000.0);
            let charger: Box<dyn probe_charger::ChargerPort> = if free {
                Box::new(dock)
            } else {
                Box::new(RefusingCharger(dock))
            };
            let mut core = core_with_world()
                .with_charger(charger)
                .with_energy_policy(0.3, 0.9);
            pinned_handovers(&mut core, &[(Pick, "M"), (Drop, "B")]);
            let low = RobotInput {
                battery: 0.2,
                ..sensing(robot, 10.0, load)
            };
            let ticks = if free {
                3
            } else {
                CHARGE_WAITING_AFTER_MS / DEFAULT_TICK_DT_MS + 2
            };
            for _ in 0..ticks {
                let decision = core.begin_tick(std::slice::from_ref(&low));
                core.finish_tick();
                let orders = decision
                    .dispatches
                    .iter()
                    .any(|d| d.spec.external_id.is_some());
                assert!(!orders, "{load:?}: {:?}", decision.dispatches);
            }
            assert_eq!(core.charge_assignments.contains_key(&robot), free);
            let waits = standing(&core, CHARGE_WAITING_CODE, robot).is_some();
            assert_eq!(waits, !free, "{load:?}");
        }
    }
}

/// The tick a robot's work ends, that work still reads under way and says nothing of
/// the payload. The drop that waits behind it goes out only to a robot that reads
/// loaded.
#[test]
fn a_drop_waiting_behind_a_move_goes_out_only_with_the_payload_aboard() {
    use probe_host_interface::HostStepKind::{Drop, Move};
    for aboard in [false, true] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world();
        let host = pinned_handovers(&mut core, &[(Move, "M")]);
        let first = core.begin_tick(&[sensing(robot, 0.0, Some(false))]);
        let drive = first.dispatches[0].task_uuid;
        core.confirm_dispatch(drive, robot);
        core.finish_tick();
        host.submit(pinned_step("DROP", Drop, "B"));
        core.begin_tick(&[sensing(robot, 5.0, Some(false))]);
        core.finish_tick();
        let mut arrived = sensing(robot, 10.0, Some(aboard));
        arrived.task_events = vec![RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: drive,
        }];
        let mut sent = 0;
        for reads in [arrived, sensing(robot, 10.0, Some(aboard))] {
            sent += core.begin_tick(&[reads]).dispatches.len();
            core.finish_tick();
        }
        assert_eq!(sent > 0, aboard);
    }
}

/// A robot that carries a payload puts it down before it takes on another, however
/// the two orders came in and whichever is the more urgent; low on charge it still
/// does, for the payload keeps it from a charger.
#[test]
fn a_laden_robot_puts_its_payload_down_before_the_next_pick() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    use probe_host_interface::OrderPriority::{Normal, Urgent};
    for soc in [0.85, 0.2] {
        for (orders, urgent) in [
            ([(Pick, "M"), (Drop, "B")], None),
            ([(Pick, "M"), (Drop, "B")], Some(Drop)),
            ([(Drop, "B"), (Pick, "M")], Some(Pick)),
        ] {
            let robot = Uuid::new_v4();
            let (core, _) = laden_core(robot);
            let mut core = core
                .with_charger(Box::new(probe_charger::StubCharger::new(
                    "dock",
                    (0.0, 0.0),
                    7_000.0,
                )))
                .with_energy_policy(0.3, 0.9);
            let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
            core.set_host(Box::new(host.clone()));
            for (kind, at) in orders {
                let priority = if urgent == Some(kind) { Urgent } else { Normal };
                host.submit(pinned_step(at, kind, at).with_priority(priority));
            }
            let reads = RobotInput {
                battery: soc,
                ..sensing(robot, 10.0, Some(true))
            };
            let mut sent = Vec::new();
            for _ in 0..3 {
                let decision = core.begin_tick(std::slice::from_ref(&reads));
                for intent in &decision.dispatches {
                    core.confirm_dispatch(intent.task_uuid, robot);
                    sent.extend(intent.spec.external_id.clone());
                }
                core.finish_tick();
            }
            assert_eq!(sent, ["B"], "{soc} {orders:?} urgent: {urgent:?}");
        }
    }
}

/// A pick waits for a drop received before it, though the pick is the more urgent
/// and the fleet does not remember the payload: the drop says it is aboard.
#[test]
fn an_urgent_pick_does_not_overtake_a_drop_received_before_it() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    let host = pinned_handovers(&mut core, &[(Drop, "B")]);
    host.submit(
        pinned_step("PICK", Pick, "M").with_priority(probe_host_interface::OrderPriority::Urgent),
    );
    let (kinds, amiss) = handovers_run(&mut core, robot, true);
    assert_eq!(kinds, ["drop", "pick"]);
    assert!(!amiss);
}

/// A drop that waits for its payload to be picked up is cancelled like any order that
/// has not begun, by the upstream or by a stop: nothing of it is aboard to hold the
/// robot for, and the robot goes on with its other work.
#[test]
fn a_drop_withdrawn_before_its_payload_is_aboard_holds_no_robot() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let waiting = |load| {
        let robot = Uuid::new_v4();
        let mut core = core_with_world();
        let host = pinned_handovers(&mut core, &[(Pick, "M"), (Drop, "B")]);
        let mut busy = sensing(robot, 0.0, load);
        busy.available = false;
        core.begin_tick(std::slice::from_ref(&busy));
        core.finish_tick();
        (robot, core, host, busy)
    };
    for load in [Some(false), None] {
        let (robot, mut core, host, busy) = waiting(load);
        host.cancel("H-1");
        core.begin_tick(&[busy]);
        core.finish_tick();
        assert!(core.held().is_empty(), "{:?}", core.held());
        assert_eq!(order_state(&core, "H-1"), OrderState::Cancelled);
        let report = host.status_of("H-1").expect("a report");
        assert!(
            !matches!(
                report.payload_location,
                Some(probe_host_interface::HostPayloadLocation::OnRobot { .. })
            ),
            "{report:?}"
        );
        let decision = core.begin_tick(&[sensing(robot, 0.0, load)]);
        assert_eq!(decision.dispatches.len(), 1, "the pick goes out");

        let (_, mut core, ..) = waiting(load);
        core.begin_stop(true);
        assert!(core.held().is_empty(), "{:?}", core.held());
    }

    // The pick withdrawn first leaves the drop to speak for itself, and the sensor
    // says there is nothing aboard.
    let (_, mut core, host, busy) = waiting(Some(false));
    for id in ["H-0", "H-1"] {
        host.cancel(id);
        for _ in 0..2 {
            core.begin_tick(std::slice::from_ref(&busy));
            core.finish_tick();
        }
    }
    assert!(core.held().is_empty(), "{:?}", core.held());
}

/// A move and a drop that come together: the move goes out whether the payload is
/// aboard already, which the drop says from the next tick on, or is put on the robot
/// where the move ends.
#[test]
fn a_move_ordered_together_with_a_drop_goes_out() {
    use probe_host_interface::HostStepKind::{Drop, Move};
    for aboard in [false, true] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world();
        pinned_handovers(&mut core, &[(Move, "M"), (Drop, "B")]);
        let mut sent = Vec::new();
        for _ in 0..3 {
            let decision = core.begin_tick(&[sensing(robot, 0.0, Some(aboard))]);
            for intent in &decision.dispatches {
                core.confirm_dispatch(intent.task_uuid, robot);
                sent.extend(intent.spec.external_id.clone());
            }
            core.finish_tick();
        }
        assert_eq!(sent, ["H-0"], "aboard: {aboard}");
        assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());
    }
}

/// The orders sent to R-1, in turn, as it does each at once and its sensor reads what
/// the last pick or drop left; `at` hands in more by the number of the tick.
fn orders_run(
    core: &mut super::super::FleetCore,
    robot: Uuid,
    mut aboard: bool,
    at: impl Fn(u32),
) -> Vec<String> {
    let mut done = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for tick in 0..24 {
        at(tick);
        let mut reads = sensing(robot, 0.0, Some(aboard));
        reads.task_events = std::mem::take(&mut done);
        let decision = core.begin_tick(&[reads]);
        for sent in &decision.dispatches {
            core.confirm_dispatch(sent.task_uuid, robot);
            match sent.spec.task_type.as_str() {
                "pick" => aboard = true,
                "drop" => aboard = false,
                _ => {}
            }
            ids.extend(sent.spec.external_id.clone());
            done.push(RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: sent.task_uuid,
            });
        }
        core.finish_tick();
    }
    ids.dedup();
    ids
}

/// In the tick a robot ends its work the fleet does not know yet what is aboard. No
/// work that names no robot takes it then: it would go for a second payload, and the
/// orders that name it would wait for as long as other work does.
#[test]
fn work_that_names_no_robot_does_not_take_one_between_its_orders() {
    use probe_host_interface::HostOrder;
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    let host = pinned_handovers(&mut core, &[(Pick, "M"), (Drop, "B")]);
    for i in 0..3 {
        host.submit(HostOrder::moving(format!("FREE-{i}"), "A"));
    }
    let ids = orders_run(&mut core, robot, false, |_| {});
    assert_eq!(ids[..2], ["H-0", "H-1"], "{ids:?}");
    assert_eq!(ids.len(), 5, "{ids:?}");

    let mut core = core_with_world();
    let host = pinned_handovers(&mut core, &[]);
    for i in 0..5 {
        host.submit(HostOrder::moving(format!("FREE-{i}"), "A"));
    }
    let ids = orders_run(&mut core, robot, false, |tick| {
        if tick == 1 {
            host.submit(pinned_step("PICK", Pick, "M"));
        }
    });
    assert_eq!(ids[1], "PICK", "{ids:?}");
}

/// A drop that names a robot says its payload is aboard, and says so too while its
/// route waits for an idle robot in the way: no transport takes the robot meanwhile.
#[test]
fn a_robot_whose_drop_waits_behind_an_idle_robot_takes_no_transport() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    use probe_host_interface::{HostOrder, HostOrderStep};
    let (line, zones) = line_world();
    let mut nodes: Vec<_> = line.nodes().cloned().collect();
    nodes.push(node("C", -10.0, 0.0));
    let mut links = line.links().to_vec();
    links.extend(two_way("CA", "C", "A"));
    let graph = probe_world::RouteGraph::from_nodes_and_links(nodes, &links);
    for load in [Some(true), None] {
        let mut core = core_on_line(&graph, zones.clone());
        let host = pinned_handovers(&mut core, &[(Drop, "B")]);
        let mut transport = HostOrder::new("FREE", "C", "A", "pallet");
        transport.steps = vec![HostOrderStep::new(Pick, "C"), HostOrderStep::new(Drop, "A")];
        host.submit(transport);
        let (robot, idle) = (Uuid::new_v4(), Uuid::new_v4());
        // Idle at `M` and taking no work itself, it found no wait node.
        let at_m = RobotInput {
            capabilities: probe_fleet_interface::Capabilities::new(),
            ..with_serial(input(idle, 10.0, 0.0, true), "R-2")
        };
        core.wait_retry.insert(idle, u64::MAX);
        let tick = |core: &mut super::super::FleetCore| {
            let decision = core.begin_tick(&[sensing(robot, 0.0, load), at_m.clone()]);
            core.finish_tick();
            let sent = decision.dispatches.into_iter();
            sent.filter_map(|d| d.spec.external_id).collect::<Vec<_>>()
        };
        for _ in 0..8 {
            assert_eq!(tick(&mut core), Vec::<String>::new(), "{load:?}");
        }
        core.wait_retry.clear();
        assert_eq!(tick(&mut core), ["H-0"], "{load:?}");
    }
}

/// Of two drops the one received first is of the payload aboard, though the other is
/// the more urgent.
#[test]
fn drops_that_wait_for_one_robot_run_as_received() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    use probe_host_interface::OrderPriority::{Normal, Urgent};
    let robot = Uuid::new_v4();
    let (mut core, _) = laden_core(robot);
    let host = pinned_handovers(&mut core, &[]);
    for (id, kind, at, priority) in [
        ("DX", Drop, "B", Normal),
        ("PY", Pick, "M", Urgent),
        ("DY", Drop, "A", Urgent),
    ] {
        host.submit(pinned_step(id, kind, at).with_priority(priority));
    }
    assert_eq!(
        orders_run(&mut core, robot, true, |_| {}),
        ["DX", "PY", "DY"]
    );
}

/// The orders of one piece of work are withdrawn at once, in whatever order, or while
/// the robot is on its way to where the payload is: the drop holds no empty robot, and
/// the upstream is not told that the payload is aboard.
#[test]
fn a_drop_withdrawn_with_its_pick_or_on_the_way_there_holds_no_robot() {
    use probe_host_interface::HostStepKind::{Drop, Move, Pick};
    let not_aboard = |core: &super::super::FleetCore, host: &crate::host_queue::QueuedHost| {
        assert!(core.held().is_empty(), "{:?}", core.held());
        let report = host.status_of("H-1").expect("a report");
        assert_eq!(report.state, HostOrderState::Cancelled);
        let told = report.payload_location;
        let aboard = matches!(
            told,
            Some(probe_host_interface::HostPayloadLocation::OnRobot { .. })
        );
        assert!(!aboard, "{told:?}");
    };
    for load in [Some(false), None] {
        for ids in [["H-0", "H-1"], ["H-1", "H-0"]] {
            let mut core = core_with_world();
            let host = pinned_handovers(&mut core, &[(Pick, "M"), (Drop, "B")]);
            let mut busy = sensing(Uuid::new_v4(), 0.0, load);
            busy.available = false;
            core.begin_tick(std::slice::from_ref(&busy));
            core.finish_tick();
            for id in ids {
                host.cancel(id);
            }
            core.begin_tick(&[busy]);
            core.finish_tick();
            not_aboard(&core, &host);
        }
    }

    let robot = Uuid::new_v4();
    let mut core = core_with_world();
    let host = pinned_handovers(&mut core, &[(Move, "M")]);
    let first = core.begin_tick(&[sensing(robot, 0.0, Some(false))]);
    core.confirm_dispatch(first.dispatches[0].task_uuid, robot);
    core.finish_tick();
    host.submit(pinned_step("H-1", Drop, "B"));
    for _ in 0..2 {
        core.begin_tick(&[sensing(robot, 5.0, Some(false))]);
        core.finish_tick();
    }
    host.cancel("H-1");
    core.begin_tick(&[sensing(robot, 5.0, Some(false))]);
    core.finish_tick();
    not_aboard(&core, &host);
}

/// An order taken in again under the id of a refused one came in when it was taken: a
/// drop withdrawn with the pick received before it holds no robot.
#[test]
fn a_drop_taken_in_after_a_refusal_is_withdrawn_before_its_pick() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut core = core_with_world();
    let host = pinned_handovers(&mut core, &[]);
    let mut busy = sensing(Uuid::new_v4(), 0.0, None);
    busy.available = false;
    for (id, kind, at) in [("D", Drop, "NOWHERE"), ("P", Pick, "M"), ("D", Drop, "B")] {
        host.submit(pinned_step(id, kind, at));
        core.begin_tick(std::slice::from_ref(&busy));
        core.finish_tick();
    }
    assert_eq!(order_state(&core, "D"), OrderState::Rejected);
    host.cancel("P");
    host.cancel("D");
    core.begin_tick(&[busy]);
    core.finish_tick();
    assert!(core.held().is_empty(), "{:?}", core.held());
    let report = host.status_of("D").expect("a report");
    assert_eq!(report.state, HostOrderState::Cancelled);
}

/// A fleet restarted with `orders` for `robot`, named as [`pinned_handovers`] names
/// them: in the ledger the first is as it was handed in, the others as the fleet
/// planned them.
fn restarted_with(
    robot: Uuid,
    orders: &[(probe_host_interface::HostStepKind, &str)],
) -> (super::super::FleetCore, crate::host_queue::QueuedHost) {
    use crate::persist::{FleetPersistSnapshot, StoredOrder};
    let mut before = core_with_world();
    pinned_handovers(&mut before, orders);
    let mut busy = sensing(robot, 0.0, None);
    busy.available = false;
    before.begin_tick(std::slice::from_ref(&busy));
    before.finish_tick();
    let mut rows: Vec<StoredOrder> = before
        .order_ledger_rows(&[busy])
        .into_iter()
        .map(StoredOrder::from)
        .collect();
    assert_eq!(rows.len(), orders.len());
    let (kind, at) = orders[0];
    rows[0].record = serde_json::to_value(pinned_step("H-0", kind, at)).unwrap();
    rows[0].missions = serde_json::json!([]);
    let (snapshot, unreadable) = FleetPersistSnapshot::from_stored(rows);
    assert!(unreadable.is_empty() && snapshot.received.len() == 1);
    let mut core = core_with_world();
    let host = pinned_handovers(&mut core, &[]);
    core.restore(snapshot);
    (core, host)
}

/// The first tick after a restart judges what a robot should carry before it takes in
/// the orders the ledger holds as handed in. The pick a planned drop waits for, or the
/// drop of what is aboard, may be one of them: no mismatch stands until they are in.
#[test]
fn a_restart_judges_no_payload_before_the_robots_orders_are_in() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let reads = |aboard| {
        let mut reads = sensing(robot, 0.0, Some(aboard));
        reads.available = false;
        [reads]
    };
    let pick_then_drop = [(Pick, "M"), (Drop, "B")];
    let drop_alone = [(Drop, "B")];
    for (orders, aboard) in [(&pick_then_drop[..], false), (&drop_alone[..], true)] {
        let (mut core, _host) = restarted_with(robot, orders);
        for tick in 0..3 {
            core.begin_tick(&reads(aboard));
            core.finish_tick();
            let alarm = standing(&core, PAYLOAD_MISMATCH_CODE, robot);
            assert!(alarm.is_none(), "tick {tick}, {orders:?}: {alarm:?}");
        }
    }

    // One that is real stands from the next tick on.
    let (mut core, _host) = restarted_with(robot, &[(Pick, "M")]);
    for stands in [false, true] {
        core.begin_tick(&reads(true));
        core.finish_tick();
        let alarm = standing(&core, PAYLOAD_MISMATCH_CODE, robot);
        assert_eq!(alarm.is_some(), stands);
    }
}

/// The ledger may hold the first order as it was handed in and the second as the fleet
/// planned it. A restart runs them as they were received all the same, and gives them
/// up from the last.
#[test]
fn a_restart_keeps_the_order_picks_and_drops_were_received_in() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let restarted = || restarted_with(robot, &[(Pick, "M"), (Drop, "B")]);
    let (mut core, _host) = restarted();
    assert_eq!(orders_run(&mut core, robot, false, |_| {}), ["H-0", "H-1"]);

    let (mut core, host) = restarted();
    let mut busy = sensing(robot, 0.0, None);
    busy.available = false;
    core.begin_tick(std::slice::from_ref(&busy));
    core.finish_tick();
    host.cancel("H-0");
    host.cancel("H-1");
    core.begin_tick(&[busy]);
    core.finish_tick();
    assert!(core.held().is_empty(), "{:?}", core.held());
}

/// An order of one step on a pallet, naming R-1. Its payload has an exposure limit
/// where the pallet is declared with one.
fn pallet_step(
    id: &str,
    kind: probe_host_interface::HostStepKind,
    at: &str,
) -> probe_host_interface::HostOrder {
    use probe_host_interface::{HostOrder, HostOrderStep};
    let mut order = HostOrder::new(id, "M", "B", "pallet").pinned_to(Some("R-1".to_owned()));
    order.steps = vec![HostOrderStep::new(kind, at)];
    order
}

/// The payloads of a pick and its drop outstay their limit together, with nothing of
/// either gone out: the drop holds no empty robot.
#[test]
fn a_drop_overdue_with_its_pick_holds_no_robot() {
    use probe_host_interface::HostPayloadLocation;
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(30));
    let host = pinned_handovers(&mut core, &[]);
    host.submit(pallet_step("PICK", Pick, "M"));
    host.submit(pallet_step("DROP", Drop, "B"));
    let mut busy = sensing(Uuid::new_v4(), 0.0, None);
    busy.available = false;
    core.begin_tick(std::slice::from_ref(&busy));
    core.finish_tick();
    assert_eq!(core.missions().len(), 2);
    core.clock.advance(31_000).unwrap();
    core.begin_tick(&[busy]);
    core.finish_tick();
    assert!(core.held().is_empty(), "{:?}", core.held());
    for id in ["PICK", "DROP"] {
        assert_eq!(order_state(&core, id), OrderState::DeadlineExceeded);
    }
    let place = host.status_of("DROP").expect("a report").payload_location;
    assert!(
        !matches!(place, Some(HostPayloadLocation::OnRobot { .. })),
        "{place:?}"
    );
}

/// R-1, busy and reading `load`, left with the order `DROP` of a payload whose order
/// `PICK` came two seconds before it, is overdue and was given up; `DROP` is overdue in
/// two seconds. `sent` says whether the pick had gone out; `between` came between them.
fn left_with_the_drop(
    robot: Uuid,
    load: Option<bool>,
    sent: bool,
    between: Option<probe_host_interface::HostOrder>,
) -> (super::super::FleetCore, crate::host_queue::QueuedHost) {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(30));
    let host = pinned_handovers(&mut core, &[]);
    host.submit(pallet_step("PICK", Pick, "M"));
    let mut reads = sensing(robot, 0.0, load);
    reads.available = sent;
    let decision = core.begin_tick(std::slice::from_ref(&reads));
    assert_eq!(decision.dispatches.len(), usize::from(sent));
    for intent in &decision.dispatches {
        core.confirm_dispatch(intent.task_uuid, robot);
        reads.reported_task = Some(intent.task_uuid);
    }
    core.finish_tick();
    reads.available = false;
    core.clock.advance(2_000).unwrap();
    if let Some(order) = between {
        host.submit(order);
    }
    host.submit(pallet_step("DROP", Drop, "B"));
    core.begin_tick(std::slice::from_ref(&reads));
    core.finish_tick();
    core.clock.advance(28_000).unwrap();
    core.begin_tick(std::slice::from_ref(&reads));
    core.finish_tick();
    if let Some(drive) = reads.reported_task.take() {
        assert_eq!(order_state(&core, "PICK"), OrderState::Processing);
        reads.task_events = cancelled_by_robot(robot, drive).task_events;
        core.begin_tick(&[reads]);
        core.finish_tick();
    }
    assert_eq!(order_state(&core, "PICK"), OrderState::DeadlineExceeded);
    assert!(!order_state(&core, "DROP").is_terminal());
    assert!(core.held().is_empty(), "{:?}", core.held());
    (core, host)
}

/// A pick and its drop handed in seconds apart are overdue seconds apart. The drop left
/// alone still has nothing to put down where nothing of the pick went out, and holds no
/// empty robot.
#[test]
fn a_drop_overdue_after_its_unsent_pick_holds_no_robot() {
    use probe_host_interface::HostPayloadLocation;
    let robot = Uuid::new_v4();
    let (mut core, host) = left_with_the_drop(robot, None, false, None);
    let mut busy = sensing(robot, 0.0, None);
    busy.available = false;
    core.clock.advance(2_000).unwrap();
    core.begin_tick(&[busy]);
    core.finish_tick();
    assert!(core.held().is_empty(), "{:?}", core.held());
    assert_eq!(order_state(&core, "DROP"), OrderState::DeadlineExceeded);
    let place = host.status_of("DROP").expect("a report").payload_location;
    assert!(
        !matches!(place, Some(HostPayloadLocation::OnRobot { .. })),
        "{place:?}"
    );
}

/// The drop left alone is held where its payload may be aboard after all: the pick had
/// gone out, the sensor read a payload, before a silence too, a person said there is
/// one, or the robot was sent on other work since.
#[test]
fn a_drop_overdue_after_its_pick_is_held_where_the_payload_may_be_aboard() {
    use probe_host_interface::HostStepKind::Move;
    let robot = Uuid::new_v4();
    let busy = |load| {
        let mut busy = sensing(robot, 0.0, load);
        busy.available = false;
        busy
    };
    let assert_held = |core: &mut super::super::FleetCore, reads: RobotInput, case: &str| {
        core.clock.advance(2_000).unwrap();
        core.begin_tick(&[reads]);
        core.finish_tick();
        assert_eq!(core.held().len(), 1, "{case}");
        assert!(!order_state(core, "DROP").is_terminal(), "{case}");
    };

    let (mut core, _host) = left_with_the_drop(robot, None, true, None);
    assert_held(&mut core, busy(None), "the pick had gone out");

    let (mut core, _host) = left_with_the_drop(robot, Some(false), false, None);
    assert_held(&mut core, busy(Some(true)), "the sensor reads a payload");

    let (mut core, _host) = left_with_the_drop(robot, Some(false), false, None);
    core.begin_tick(&[busy(Some(true))]);
    core.finish_tick();
    let mut silent = busy(Some(true));
    silent.silent = true;
    assert_held(&mut core, silent, "it read a payload before its silence");

    let (mut core, _host) = left_with_the_drop(robot, None, false, None);
    core.settle_payload(robot, true).expect("no work under way");
    assert_held(&mut core, busy(None), "a person said a payload is aboard");

    for reported_first in [false, true] {
        let between = pinned_step("MOVE", Move, "M");
        let (mut core, _host) = left_with_the_drop(robot, None, false, Some(between));
        let decision = core.begin_tick(&[sensing(robot, 0.0, None)]);
        assert_eq!(decision.dispatches.len(), 1);
        let drive = &decision.dispatches[0];
        assert_eq!(drive.spec.external_id.as_deref(), Some("MOVE"));
        let mut moving = busy(None);
        moving.reported_task = Some(drive.task_uuid);
        if reported_first {
            core.finish_tick();
            core.begin_tick(std::slice::from_ref(&moving));
        }
        core.confirm_dispatch(drive.task_uuid, robot);
        core.finish_tick();
        let case = format!("sent on other work, reported first: {reported_first}");
        assert_held(&mut core, moving, &case);
    }
}

/// The upstream may withdraw a pick because the payload was put on the robot by hand:
/// the drop it leaves standing is held once overdue.
#[test]
fn a_drop_overdue_after_its_pick_was_withdrawn_is_held() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(30));
    let host = pinned_handovers(&mut core, &[]);
    host.submit(pallet_step("PICK", Pick, "M"));
    host.submit(pallet_step("DROP", Drop, "B"));
    let mut busy = sensing(Uuid::new_v4(), 0.0, None);
    busy.available = false;
    core.begin_tick(std::slice::from_ref(&busy));
    core.finish_tick();
    host.cancel("PICK");
    core.begin_tick(std::slice::from_ref(&busy));
    core.finish_tick();
    assert_eq!(order_state(&core, "PICK"), OrderState::Cancelled);
    core.clock.advance(31_000).unwrap();
    core.begin_tick(&[busy]);
    core.finish_tick();
    assert_eq!(core.held().len(), 1);
}

/// A drop that waits behind a move is no reason to keep the robot from the move, nor
/// from a charger, though the two came while it could take neither.
#[test]
fn a_drop_behind_a_move_keeps_an_empty_robot_from_nothing() {
    use probe_host_interface::HostStepKind::{Drop, Move};
    for (soc, load) in [(0.85, Some(false)), (0.2, Some(false)), (0.2, None)] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world()
            .with_charger(Box::new(probe_charger::StubCharger::new(
                "dock",
                (0.0, 0.0),
                7_000.0,
            )))
            .with_energy_policy(0.3, 0.9);
        pinned_handovers(&mut core, &[(Move, "M"), (Drop, "B")]);
        let reads = RobotInput {
            battery: soc,
            ..sensing(robot, 0.0, load)
        };
        for _ in 0..3 {
            let busy = RobotInput {
                available: false,
                ..reads.clone()
            };
            core.begin_tick(&[busy]);
            core.finish_tick();
        }
        assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());
        let sent: Vec<_> = core
            .begin_tick(&[reads])
            .dispatches
            .into_iter()
            .filter_map(|d| d.spec.external_id)
            .collect();
        let low = soc < 0.3;
        assert_eq!(
            core.charge_assignments.contains_key(&robot),
            low,
            "{load:?}"
        );
        assert_eq!(sent, if low { vec![] } else { vec!["H-0".to_owned()] });
    }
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
    let update_task = d2.signals[0].hold_ticket;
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
    let told = core.cancel_mission(left.as_uuid()).expect("cancelled");
    let let_go = cancelled_by_robot(r2, told[0].1).task_events;
    core.begin_tick(&[at(r2, 20.0, "AMR-2", let_go)]);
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

/// A robot on the link into a dock backs out to the entry node before it comes in, so the time
/// it is chosen by for work there counts that way: it grows with how far in the robot stands.
/// A robot at the entry node only comes in, and the time to any other place is as it was.
#[test]
fn the_time_to_a_dock_from_within_counts_the_way_back_out() {
    use super::super::tests::{core_at_dock, with_drive_said};

    let mut core = core_at_dock();
    let robot = Uuid::new_v4();
    let mut ms = |place: &str, x: f64| {
        let at = with_drive_said(loader(robot, x), true, false);
        let robots = core.gather_robot_views(std::slice::from_ref(&at));
        let tasks = [super::super::TaskView {
            task_id: Uuid::new_v4(),
            required_capabilities: Vec::new(),
            place: Some(place.to_owned()),
        }];
        let estimates = core.estimate(&tasks, &robots, &[at]);
        estimates.first().map(|e| e.robots[0].1).expect("a way")
    };
    let entry = ms("P-DOCK", 20.0);
    let (near, far) = (ms("P-DOCK", 20.5), ms("P-DOCK", 21.0));
    assert!(entry < near && near < far, "{entry} < {near} < {far}");
    let just_past = ms("P-DOCK", 20.22);
    assert!(entry < just_past && just_past < near, "{just_past}");
    assert!(ms("A", 20.5) < ms("A", 21.0));
}
