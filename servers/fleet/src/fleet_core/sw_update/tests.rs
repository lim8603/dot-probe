use super::super::tests::{
    alarm_on, at_service_point, core_with_service_points, held_for_update, hold_ticks, input,
    order_state, refusal, through_the_ledger, with_serial,
};
use super::super::{
    FleetCore, HostOrderState, OrderState, ProbeEvent, SW_UPDATE_FAILED_CODE,
    SW_UPDATE_OVERDUE_CODE, SW_UPDATE_RESIGNAL_MS, TaskBinding, UpdateOutcome, UpdateReadySignal,
    Uuid,
};
use probe_fleet_interface::RobotTaskEvent;
use probe_host_interface::{HostRejectionReason, HostSystem};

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

/// Installing again after a failure releases the robot and lowers the alarm.
#[test]
fn an_install_after_a_failure_lowers_its_alarm() {
    let (mut core, robot, hold, _) = held_for_update();
    core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Failed("x".to_owned()));

    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );

    assert!(!alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));
}

/// The robot at its service point, renamed while it is held there.
fn renamed_at_service_point(robot: Uuid) -> super::super::RobotInput {
    with_serial(at_service_point(robot), "AMR-2")
}

#[test]
fn an_install_after_a_rename_closes_the_hold() {
    let (mut core, robot, hold, _) = held_for_update();
    core.begin_tick(&[renamed_at_service_point(robot)]);
    core.finish_tick();
    assert_eq!(
        core.complete_software_update(Uuid::new_v4(), "rel-9", hold),
        Ok(false),
        "another robot's outcome"
    );
    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
}

#[test]
fn a_failure_after_a_rename_stands_on_the_hold() {
    let (mut core, robot, hold, _) = held_for_update();
    core.begin_tick(&[renamed_at_service_point(robot)]);
    core.finish_tick();
    let failed = UpdateOutcome::Failed("x".to_owned());
    assert!(
        !core.settle_software_update(Uuid::new_v4(), "rel-9", hold, failed),
        "another robot's outcome"
    );
    assert!(core.settle_software_update(
        robot,
        "rel-9",
        hold,
        UpdateOutcome::Failed("x".to_owned()),
    ));
}

#[test]
fn a_restarted_fleet_closes_a_hold_renamed_meanwhile() {
    let (before, robot, hold, _) = held_for_update();
    let inputs = [renamed_at_service_point(robot)];
    let mut after = core_with_service_points();
    after.restore(through_the_ledger(&before, &inputs));
    after.begin_tick(&inputs);
    assert_eq!(
        after.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
}

/// A hold dispatched to a robot that has lost its name since the order is
/// still signalled: Solution knows the robot by its id.
#[test]
fn a_hold_is_signalled_for_a_robot_that_has_lost_its_name() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-NAMELESS",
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
    let d2 = core.begin_tick(&[arrived]);

    assert_eq!(
        d2.signals,
        vec![UpdateReadySignal {
            robot_id: robot,
            release_id: "rel-9".to_owned(),
            hold_ticket: d2.dispatches[0].task_uuid,
        }]
    );
}

/// The hold task's start and end on the timeline, in order.
fn hold_moves(core: &FleetCore, hold: Uuid) -> Vec<&'static str> {
    let id = hold.to_string();
    core.event_log()
        .events()
        .iter()
        .filter_map(|e| match e {
            ProbeEvent::TaskStarted { task_id, .. } if *task_id == id => Some("started"),
            ProbeEvent::TaskCompleted { task_id, .. } if *task_id == id => Some("completed"),
            _ => None,
        })
        .collect()
}

/// An install that succeeds before the robot said it started the hold starts
/// it on the timeline once, ahead of its end; one already started is not
/// started again.
#[test]
fn an_install_before_the_holds_start_notes_the_start_once() {
    let (mut core, robot, hold, _) = held_for_update();
    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
    assert_eq!(hold_moves(&core, hold), ["started", "completed"]);

    let (mut core, robot, hold, _) = held_for_update();
    let mut started = at_service_point(robot);
    started.task_events = vec![RobotTaskEvent::TaskStarted {
        robot_id: robot,
        task_id: hold,
    }];
    core.begin_tick(&[started]);
    core.finish_tick();
    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
    assert_eq!(hold_moves(&core, hold), ["started", "completed"]);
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
            robot_id: robot,
            release_id: "rel-9".to_owned(),
            hold_ticket: hold,
        }],
        "a repeat carries the same ticket"
    );

    core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Failed("x".to_owned()));
    assert!(hold_ticks(&mut core, robot, every + 1).is_empty());
}

/// An update with no outcome past its time limit raises an alarm, keeping the
/// robot held; the failure that comes later takes its place.
#[test]
fn an_update_past_its_time_limit_raises_an_alarm() {
    let (mut core, robot, hold, _) = held_for_update();
    core.set_sw_update_timeout_ms(1_000);

    hold_ticks(&mut core, robot, 3);
    assert!(!alarm_on(&core, SW_UPDATE_OVERDUE_CODE, robot));
    hold_ticks(&mut core, robot, 3);
    assert!(alarm_on(&core, SW_UPDATE_OVERDUE_CODE, robot));
    assert_eq!(order_state(&core, "SW-HELD"), OrderState::Processing);

    core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Failed("x".to_owned()));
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
            robot_id: robot,
            release_id: "rel-9".to_owned(),
            hold_ticket: hold,
        }),
        "{:?}",
        decision.signals
    );
    assert!(
        !after.settle_software_update(robot, "rel-9", Uuid::new_v4(), UpdateOutcome::Cancelled),
        "another ticket ends nothing"
    );
    assert_eq!(
        after.complete_software_update(robot, "rel-9", hold),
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
/// the same robot and release ends nothing, and the current hold's ticket ends it.
#[test]
fn a_late_outcome_for_an_earlier_hold_does_not_end_the_next() {
    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let robot = Uuid::new_v4();

    // T1 ends: a person cancelled it, and the upstream hears so.
    let t1 = hold_for(&mut core, &host, robot, "SW-T1");
    assert!(core.settle_software_update(robot, "rel-9", t1, UpdateOutcome::Cancelled));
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
    assert!(!core.settle_software_update(robot, "rel-9", t1, UpdateOutcome::Cancelled));
    assert!(!core.settle_software_update(
        robot,
        "rel-9",
        t1,
        UpdateOutcome::Failed("late".to_owned())
    ));
    assert_eq!(core.complete_software_update(robot, "rel-9", t1), Ok(false));
    assert!(!alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));
    core.finish_tick();
    assert_eq!(order_state(&core, "SW-T2"), OrderState::Processing);

    // T2's ticket must still agree with the robot and release.
    assert!(!core.settle_software_update(Uuid::new_v4(), "rel-9", t2, UpdateOutcome::Cancelled));
    assert_eq!(core.complete_software_update(robot, "rel-x", t2), Ok(false));

    // T2's own ticket settles it.
    assert!(core.settle_software_update(robot, "rel-9", t2, UpdateOutcome::Failed("x".to_owned())));
    assert!(alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));

    // T2's own ticket ends T2.
    assert_eq!(core.complete_software_update(robot, "rel-9", t2), Ok(true));
    core.finish_tick();
    assert_eq!(order_state(&core, "SW-T2"), OrderState::Completed);
}

/// An outcome for an update nothing holds settles nothing.
#[test]
fn an_outcome_for_no_held_update_settles_nothing() {
    let (mut core, robot, hold, _) = held_for_update();
    assert!(!core.settle_software_update(robot, "rel-other", hold, UpdateOutcome::Cancelled));
    assert!(!core.settle_software_update(Uuid::new_v4(), "rel-9", hold, UpdateOutcome::Cancelled));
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
