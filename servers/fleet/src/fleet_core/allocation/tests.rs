use super::super::tests::{
    core_with_service_points, core_with_world, input, laden_core, loader, order_state,
    pinned_steps_order, run_dispatches, run_sensed_order, sensing, standing, through_the_ledger,
    with_serial,
};
use super::super::{
    AlarmGrade, HostOrderState, OrderState, PAYLOAD_MISMATCH_CODE, RobotInput, Uuid,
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

/// A pick and the drop of what it picks can come as two orders in one tick, in
/// either order. The pick goes out to the empty robot, and the drop once the payload
/// is aboard; nothing is amiss meanwhile.
#[test]
fn a_pick_and_its_drop_ordered_together_run_one_after_the_other() {
    use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, OrderIntent};
    let order = |id: &str, kind: HostStepKind, at: &str| {
        let intent = OrderIntent::Move {
            destination: at.to_owned(),
            robot: Some("R-1".to_owned()),
        };
        let mut order = HostOrder::from_intent(id, intent);
        order.steps = vec![HostOrderStep::new(kind, at)];
        order
    };
    let pick = order("PICK", HostStepKind::Pick, "M");
    let drop = order("DROP", HostStepKind::Drop, "B");
    for orders in [[pick.clone(), drop.clone()], [drop, pick]] {
        let robot = Uuid::new_v4();
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        for order in orders {
            host.submit(order);
        }
        let mut aboard = false;
        let mut done = Vec::new();
        let mut kinds = Vec::new();
        for _ in 0..12 {
            let mut reads = sensing(robot, 0.0, Some(aboard));
            reads.task_events = std::mem::take(&mut done);
            let decision = core.begin_tick(&[reads]);
            assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());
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
        assert_eq!(kinds, ["pick", "drop"]);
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
