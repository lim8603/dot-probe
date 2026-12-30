use super::super::tests::{
    any_robot, back_without, cancelled_by_robot, core_with_service_points, core_with_world,
    declare_pallet, event_names, fake_wall, finished, input, order_state, payload_facts, refusal,
    released_over, report, roll_robot, set_wall, takes_new_work, through_the_ledger,
    transport_order, transport_past_the_pickup, with_serial, with_upstream,
};
use super::super::{
    EndReason, FleetCore, FleetPersistSnapshot, HostOrderState, Interrupt, MissionState,
    OrderRecord, OrderSource, OrderState, PayloadJudgement, ProcessOutcome, RejectionReason,
    TERMINAL_ORDER_RETENTION, TaskState, Uuid,
};
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;
use probe_host_interface::{HostRejectionReason, HostSystem};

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

/// Before the pickup nothing was handed over: failed for the last time, the order fails and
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
    core.on_its_last_try();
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

/// An order accepted before a restart waits for the robots to be heard again: where they are is
/// not known until then, which is the restart's timing and no reason to refuse it.
#[test]
fn a_restored_order_waits_for_the_robots_to_be_heard() {
    use probe_host_interface::HostOrder;

    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    core.restore(FleetPersistSnapshot {
        received: vec![(
            OrderSource::OrderSimulator,
            HostOrder::new("MES-BACK", "M", "B", "pallet").with_order_id(Uuid::new_v4()),
        )],
        ..FleetPersistSnapshot::default()
    });
    let robot = Uuid::new_v4();
    let mut unheard = input(robot, 0.0, 0.0, false);
    unheard.heard = false;
    unheard.localized = false;
    core.begin_tick(&[unheard]);
    assert!(host.status_of("MES-BACK").is_none(), "waits, not refused");

    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let report = host.status_of("MES-BACK").expect("judged once heard");
    assert_eq!(report.state, HostOrderState::Processing);
}

/// Robots that are all heard and none of which knows where it is are no matter of timing: a
/// restored order is refused as a fresh one is.
#[test]
fn a_restored_order_is_refused_once_every_robot_is_heard_and_none_is_placed() {
    use probe_host_interface::HostOrder;

    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    core.restore(FleetPersistSnapshot {
        received: vec![(
            OrderSource::OrderSimulator,
            HostOrder::new("MES-LOST", "M", "B", "pallet").with_order_id(Uuid::new_v4()),
        )],
        ..FleetPersistSnapshot::default()
    });
    let mut lost = [Uuid::new_v4(), Uuid::new_v4()].map(|robot| input(robot, 0.0, 0.0, false));
    for robot in &mut lost {
        robot.localized = false;
    }
    lost[1].heard = false;
    core.begin_tick(&lost);
    assert!(
        host.status_of("MES-LOST").is_none(),
        "one is still to report"
    );

    lost[1].heard = true;
    core.begin_tick(&lost);
    assert_eq!(
        refusal(&host, "MES-LOST"),
        HostRejectionReason::PositionUnknown
    );
}

/// A robot of the roster that is switched off is never heard. A restored order waits for it no
/// longer than anything waits for a robot after a restart, and is then judged by the others.
#[test]
fn a_restored_order_waits_only_so_long_for_a_robot_that_is_never_heard() {
    use probe_host_interface::HostOrder;

    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    core.restore(FleetPersistSnapshot {
        received: vec![(
            OrderSource::OrderSimulator,
            HostOrder::new("MES-OFF", "M", "B", "pallet").with_order_id(Uuid::new_v4()),
        )],
        ..FleetPersistSnapshot::default()
    });
    let mut robots = [Uuid::new_v4(), Uuid::new_v4()].map(|robot| input(robot, 0.0, 0.0, false));
    for robot in &mut robots {
        robot.localized = false;
    }
    robots[1].heard = false;
    core.begin_tick(&robots);
    core.finish_tick();
    core.clock.advance(700).expect("it runs");
    core.begin_tick(&robots);
    core.finish_tick();
    assert!(host.status_of("MES-OFF").is_none(), "it waits");
    core.clock.advance(700).expect("it runs");
    core.begin_tick(&robots);
    assert_eq!(
        refusal(&host, "MES-OFF"),
        HostRejectionReason::PositionUnknown
    );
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

    // Tick 2: arrived → the fleet holds the robot (out of the pool).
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
    let hold_task = d2.signals[0].hold_ticket;
    assert_eq!(
        core.mission_robot.get(&mission_id),
        Some(&r1),
        "the robot is pinned while it holds"
    );

    // A loopback for a robot/release the fleet is not holding closes nothing.
    assert_eq!(
        core.complete_software_update(r1, "wrong-release", hold_task),
        Ok(false),
        "a stale release matches no held update"
    );
    assert_eq!(
        core.complete_software_update(Uuid::new_v4(), "rel-9", hold_task),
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
        core.complete_software_update(r1, "rel-9", hold_task),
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

/// An order with no dictated steps asks for navigation and nothing else —
/// the step-based check must not narrow what already worked.
#[test]
fn a_mode_a_order_still_needs_only_navigation() {
    assert_eq!(
        FleetCore::required_capabilities(&[]),
        vec![capability::NAVIGATION]
    );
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

/// An overdue order whose robot is on the way to its payload must interrupt it —
/// the same reason a withdrawal does (a robot that keeps driving is not
/// stopped) — and ends once that robot says it let the work go.
#[test]
fn an_overdue_order_interrupts_the_robot_carrying_it() {
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(1));
    let host = with_upstream(&mut core, "MES-DL2");
    let robot = Uuid::new_v4();

    // Tick 1: the order is admitted and its first leg dispatches; bind it to
    // the robot so a later cancel has someone to interrupt.
    let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let task = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    core.finish_tick();

    // Tick to the deadline (1200 ms); the robot is busy, nothing completes.
    let mut told = false;
    for _ in 0..6 {
        let decision = core.begin_tick(&[input(robot, 5.0, 0.0, false)]);
        told |= decision.interrupts.iter().any(|i| {
            i.robot_id == robot
                && matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == task)
        });
    }
    assert!(told, "the robot must be interrupted");
    assert_eq!(core.orders()[0].order().state(), OrderState::Processing);

    core.begin_tick(&[cancelled_by_robot(robot, task)]);
    assert_eq!(
        core.orders()[0].order().state(),
        OrderState::DeadlineExceeded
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
    declare_pallet(&mut core, Some(10));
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

/// An order of a declared type takes its deadline from the limit the
/// declaration carries: intake time plus that many seconds.
#[test]
fn an_order_of_a_declared_type_takes_its_deadline_from_the_declaration() {
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(30));
    let _host = with_upstream(&mut core, "MES-DLA");
    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
    let taken_in = core.sim_time_ms();
    assert_eq!(core.orders()[0].deadline_ms(), Some(taken_in + 30_000));
}

/// A declared type that sets no limit gives its order no deadline.
#[test]
fn a_declared_type_without_a_limit_gives_its_order_no_deadline() {
    let mut core = core_with_world();
    declare_pallet(&mut core, None);
    let _host = with_upstream(&mut core, "MES-DLB");
    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
    assert_eq!(core.orders().len(), 1);
    assert_eq!(core.orders()[0].deadline_ms(), None);
}

/// An order of an undeclared type is refused at intake, before any deadline
/// is stamped for it, whatever limit another type declares.
#[test]
fn an_order_of_an_undeclared_type_is_refused_before_any_deadline() {
    use crate::payload_fit::{DeclaredPayload, PayloadFacts};
    let mut core = core_with_world();
    core.set_payload_facts(PayloadFacts {
        declared: Some(std::collections::BTreeMap::from([(
            "roll".to_owned(),
            DeclaredPayload {
                max_exposure_secs: Some(30),
                ..DeclaredPayload::default()
            },
        )])),
        ..PayloadFacts::default()
    });
    let host = with_upstream(&mut core, "MES-DLC");
    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
    assert_eq!(
        refusal(&host, "MES-DLC"),
        HostRejectionReason::UnknownPayloadType
    );
    assert!(core.orders().iter().all(|r| r.deadline_ms().is_none()));
}

/// A payload type with no declared limit is never expired — the common case.
#[test]
fn an_order_whose_payload_has_no_limit_is_never_expired() {
    let mut core = core_with_world();
    // Declared, but with no limit.
    declare_pallet(&mut core, None);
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

/// An order whose deadline passed while the fleet was down ends on the first
/// tick after the restart.
#[test]
fn a_deadline_that_passed_during_the_downtime_ends_the_order_at_once() {
    let robot = Uuid::new_v4();
    let mut before = core_with_world();
    before.set_wall_clock(fake_wall);
    declare_pallet(&mut before, Some(1));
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

/// A core holding one template, `JT-CARRY`, that goes by M to B and whose orders carry
/// `payload`, with the order `MES-JTP` from it submitted.
fn core_with_template(payload: Option<&str>) -> (FleetCore, crate::host_queue::QueuedHost) {
    use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, OrderIntent};
    let mut core = core_with_world();
    core.set_payload_facts(payload_facts());
    core.set_templates(crate::template::TemplateRegistry::from_templates([(
        "JT-CARRY".to_owned(),
        crate::template::JobTemplate::new(vec![
            HostOrderStep::new(HostStepKind::Move, "M"),
            HostOrderStep::new(HostStepKind::Move, "B"),
        ])
        .with_payload_type(payload.map(str::to_owned)),
    )]));
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "MES-JTP",
        OrderIntent::JobTemplate {
            template_id: "JT-CARRY".to_owned(),
            bindings: std::collections::BTreeMap::new(),
        },
    ));
    (core, host)
}

/// An order from a template that says its payload type is judged by it as a transport is: an
/// undeclared one is refused, one no robot here carries is refused, and the work passes over
/// a nearer robot that does not carry it.
#[test]
fn a_job_template_order_is_judged_by_the_payload_its_template_says() {
    let (mut core, host) = core_with_template(Some("drum"));
    core.begin_tick(&[any_robot(0.0)]);
    assert_eq!(
        refusal(&host, "MES-JTP"),
        HostRejectionReason::UnknownPayloadType
    );

    let (mut core, host) = core_with_template(Some("pallet"));
    core.begin_tick(&[roll_robot(0.0)]);
    assert_eq!(
        refusal(&host, "MES-JTP"),
        HostRejectionReason::NoCapableRobot
    );

    let (mut core, _host) = core_with_template(Some("pallet"));
    let (near, far) = (roll_robot(0.0), any_robot(19.0));
    let carrier = far.robot_id;
    let robots = [near, far];
    let mut sent = Vec::new();
    for _ in 0..4 {
        let decision = core.begin_tick(&robots);
        sent.extend(decision.dispatches.iter().map(|d| d.robot_id));
        core.finish_tick();
    }
    assert!(!sent.is_empty(), "the work went out");
    assert!(sent.iter().all(|robot| *robot == carrier), "{sent:?}");
    assert_eq!(
        core.orders()[0].order().spec().payload_type(),
        Some("pallet")
    );
}

/// A template that says none has its orders taken as before the word for it: whichever robot
/// is nearest, whatever its slots take, and with no exposure deadline.
#[test]
fn a_job_template_order_without_a_payload_is_judged_by_none() {
    let (mut core, _host) = core_with_template(None);
    let robots = [roll_robot(0.0), any_robot(19.0)];
    let nearest = robots[0].robot_id;
    let mut sent = Vec::new();
    for _ in 0..4 {
        let decision = core.begin_tick(&robots);
        sent.extend(decision.dispatches.iter().map(|d| d.robot_id));
        core.finish_tick();
    }
    assert_eq!(sent.first(), Some(&nearest), "{sent:?}");
    assert_eq!(core.orders()[0].order().spec().payload_type(), None);
    assert_eq!(core.orders()[0].deadline_ms(), None);
}

/// The type an order was taken in with stays with it: through a template changed since, and
/// through the ledger. Its exposure limit runs from the intake.
#[test]
fn a_job_template_order_keeps_the_payload_it_was_taken_in_with() {
    let robot = Uuid::new_v4();
    let (mut core, _host) = core_with_template(Some("pallet"));
    declare_pallet(&mut core, Some(30));
    core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let taken_in = core.sim_time_ms();
    assert_eq!(core.orders()[0].deadline_ms(), Some(taken_in + 30_000));

    core.set_templates(crate::template::TemplateRegistry::default());
    let snapshot = through_the_ledger(&core, &[input(robot, 0.0, 0.0, true)]);
    let mut after = core_with_world();
    after.restore(snapshot);
    after.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let restored = after
        .orders()
        .iter()
        .find(|r| r.external_id() == "MES-JTP")
        .expect("restored");
    assert_eq!(restored.order().spec().payload_type(), Some("pallet"));
}
