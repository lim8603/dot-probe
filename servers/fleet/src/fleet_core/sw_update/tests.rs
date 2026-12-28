use super::super::tests::{
    alarm_on, at_service_point, cancelled_by_robot, core_with_service_points, handed_over,
    held_for_update, hold_ticks, input, line_world, link, nav_mission_to, node, on_boot,
    order_state, parts_of, refusal, square_zone, through_the_ledger, two_way, with_serial,
};
use super::super::{
    CHARGE_WAITING_AFTER_MS, CHARGE_WAITING_CODE, CONTRACT_VERSION, ChargeDone, FleetCore,
    HOLD_RESEND_EVERY_MS, HostOrderState, OrderState, ProbeEvent, REJOIN_AFTER_AUTO_MS, RobotInput,
    SW_UPDATE_FAILED_CODE, SW_UPDATE_OVERDUE_CODE, SW_UPDATE_RESIGNAL_MS, SitePolicy, TaskBinding,
    TaskState, TickDecision, UnstartedOnStop, UpdateOutcome, UpdateReadySignal, Uuid, WorkDone,
};
use probe_charger::{ChargerPort, StubCharger};
use probe_fleet_interface::{Interrupt, RobotTaskEvent, capability};
use probe_host_interface::{HostRejectionReason, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, Zone, ZoneTaxonomy};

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
/// mission does not complete — the fleet takes its `software-update` task,
/// which keeps the robot occupied (out of the pool) until the install is done.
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
    // The mission does not resolve — the fleet holds the same robot instead.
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
    assert!(d2.dispatches.is_empty(), "the robot is sent no hold");
    let hold = d2.signals[0].hold_ticket;
    assert_eq!(
        core.task_robot.get(&hold),
        Some(&r1),
        "held by the same robot"
    );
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

/// A hold taken on a robot that has lost its name since the order is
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
            hold_ticket: core.missions()[0].dag().tasks()[1].id().as_uuid(),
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

/// Submits a `rel-9` update `order` for `robot` and drives the robot to its
/// service point, where the fleet holds it. Returns the hold task.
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
    assert_eq!(d2.signals.len(), 1, "one readiness signal for the hold");
    let hold = d2.signals[0].hold_ticket;
    assert_eq!(
        core.task_robot.get(&hold),
        Some(&robot),
        "the signal names the hold bound to the robot"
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

/// A core whose `AMR-1` has just arrived at SL for release `rel-9` (order
/// `SW-OWN`), its reports shaped by `as_robot`: the core, the robot and the
/// arrival tick. Nothing was confirmed for the hold.
fn arrived_for_update(
    core: FleetCore,
    as_robot: fn(RobotInput) -> RobotInput,
) -> (FleetCore, Uuid, TickDecision) {
    arrived_among(core, as_robot, &[])
}

/// [`arrived_for_update`] with `others` on the site.
fn arrived_among(
    mut core: FleetCore,
    as_robot: fn(RobotInput) -> RobotInput,
    others: &[RobotInput],
) -> (FleetCore, Uuid, TickDecision) {
    use probe_host_interface::{HostOrder, OrderIntent};

    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-OWN",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    let robot = Uuid::new_v4();
    let at = |x| as_robot(with_serial(input(robot, x, 0.0, true), "AMR-1"));
    let nav_task = core.begin_tick(&[at(0.0)]).dispatches[0].task_uuid;
    core.confirm_dispatch(nav_task, robot);
    let mut arrived = at(-10.0);
    arrived.task_events = drive_done(robot, nav_task);
    let mut all = vec![arrived];
    all.extend_from_slice(others);
    let arrival = core.begin_tick(&all);
    core.finish_tick();
    (core, robot, arrival)
}

/// A core whose `AMR-1` drives to SL for release `rel-9` (order `SW-OWN`): the
/// core, the robot and the drive.
fn driving_for_update(mut core: FleetCore) -> (FleetCore, Uuid, Uuid) {
    use probe_host_interface::{HostOrder, OrderIntent};

    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-OWN",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    let robot = Uuid::new_v4();
    let start = with_serial(input(robot, 0.0, 0.0, true), "AMR-1");
    let drive = core.begin_tick(&[start]).dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    (core, robot, drive)
}

fn drive_done(robot: Uuid, task: Uuid) -> Vec<RobotTaskEvent> {
    vec![
        RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: task,
        },
        RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: task,
        },
    ]
}

fn plain(robot: RobotInput) -> RobotInput {
    robot
}

/// A robot that reports all it runs, so the fleet keeps no binding of its own
/// for it in the ledger and takes its silence on a task as the task lost.
fn reports_all(mut robot: RobotInput) -> RobotInput {
    robot.capabilities.add(capability::FULL_FIDELITY_STATE);
    robot
}

/// `AMR-1` at SL, running nothing.
fn idle_at_sl(robot: Uuid, as_robot: fn(RobotInput) -> RobotInput) -> RobotInput {
    as_robot(with_serial(input(robot, -10.0, 0.0, true), "AMR-1"))
}

fn state_of(core: &FleetCore, task: Uuid) -> Option<TaskState> {
    core.find_task(task).map(crate::task::Task::state)
}

/// The hold stands: out with the robot, its order open, and ended by the
/// install's outcome.
fn assert_held(core: &mut FleetCore, robot: Uuid, hold: Uuid) {
    assert_eq!(state_of(core, hold), Some(TaskState::Dispatched));
    assert_eq!(order_state(core, "SW-OWN"), OrderState::Processing);
    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
    core.finish_tick();
    assert_eq!(order_state(core, "SW-OWN"), OrderState::Completed);
}

/// The fleet keeps the hold itself: the robot is sent nothing, the hold is
/// bound to it, and readiness goes to Solution once.
#[test]
fn an_update_hold_is_not_sent_to_the_robot() {
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
    assert!(arrival.dispatches.is_empty(), "{:?}", arrival.dispatches);
    assert_eq!(arrival.signals.len(), 1);
    let hold = arrival.signals[0].hold_ticket;
    assert_eq!(state_of(&core, hold), Some(TaskState::Dispatched));
    assert_eq!(core.task_robot.get(&hold), Some(&robot));

    let next = core.begin_tick(&[idle_at_sl(robot, plain)]);
    assert!(next.dispatches.is_empty(), "{:?}", next.dispatches);
    assert!(next.signals.is_empty(), "{:?}", next.signals);
}

/// Readiness says the robot stands with nothing to drive: a robot still
/// rolling, or running a task other than the drive it just ended, is not held
/// yet.
#[test]
fn the_hold_starts_once_the_robot_stands_with_no_task() {
    fn rolling(mut robot: RobotInput) -> RobotInput {
        if robot.position.0 < 0.0 {
            robot.drive.speed = 0.5;
        }
        robot
    }
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), rolling);
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);

    let mut busy = idle_at_sl(robot, plain);
    busy.reported_executing = Some(Uuid::new_v4());
    let decision = core.begin_tick(&[busy]);
    assert!(decision.signals.is_empty(), "{:?}", decision.signals);

    // A task of this mission not yet finished is one it still holds.
    let unfinished = core.missions()[0].dag().tasks()[1].id().as_uuid();
    let mut holding = idle_at_sl(robot, plain);
    holding.reported_executing = Some(unfinished);
    let decision = core.begin_tick(&[holding]);
    assert!(decision.signals.is_empty(), "{:?}", decision.signals);

    // A robot that keeps naming the drive it ended holds no task.
    let drive = core.missions()[0].dag().tasks()[0].id().as_uuid();
    let mut done = idle_at_sl(robot, plain);
    done.reported_executing = Some(drive);
    let decision = core.begin_tick(&[done]);
    assert_eq!(decision.signals.len(), 1, "{:?}", decision.signals);
}

/// Installed, failed and then cancelled, or cancelled from the console: the
/// hold ends and the robot is sent nothing.
#[test]
fn the_end_of_a_hold_sends_the_robot_nothing() {
    type End = fn(&mut FleetCore, Uuid, Uuid);
    let installed: End = |core, robot, hold| {
        assert_eq!(
            core.complete_software_update(robot, "rel-9", hold),
            Ok(true)
        );
    };
    let failed_then_cancelled: End = |core, robot, hold| {
        let failed = UpdateOutcome::Failed("x".to_owned());
        assert!(core.settle_software_update(robot, "rel-9", hold, failed));
        assert!(core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Cancelled));
    };
    let cancelled_here: End = |core, _, _| {
        let mission = core.missions()[0].id().as_uuid();
        assert_eq!(core.cancel_mission(mission).unwrap(), Vec::new());
    };
    for (end, ends_as) in [
        (installed, OrderState::Completed),
        (failed_then_cancelled, OrderState::Cancelled),
        (cancelled_here, OrderState::Cancelled),
    ] {
        let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
        let hold = arrival.signals[0].hold_ticket;
        end(&mut core, robot, hold);
        core.finish_tick();
        let next = core.begin_tick(&[idle_at_sl(robot, plain)]);
        assert!(next.interrupts.is_empty(), "{:?}", next.interrupts);
        assert!(next.dispatches.is_empty(), "{:?}", next.dispatches);
        assert_eq!(order_state(&core, "SW-OWN"), ends_as);
    }
}

/// An install restarts the robot's software: back on a new boot with no task,
/// for longer than the claim window, it has lost nothing.
#[test]
fn a_rebooted_robot_keeps_its_hold() {
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), reports_all);
    let hold = arrival.signals[0].hold_ticket;

    for boot in ["b1", "b2"] {
        let back = on_boot(idle_at_sl(robot, reports_all), boot, None);
        core.begin_tick(std::slice::from_ref(&back));
        core.clock.advance(core.claim_window_ms).unwrap();
        core.begin_tick(&[back]);
        core.finish_tick();
    }

    assert_held(&mut core, robot, hold);
}

/// A restarted fleet stands the hold up from the ledger alone: the robot
/// reports no task, or is away being installed, and claims nothing.
#[test]
fn a_restarted_fleet_keeps_a_hold_no_robot_claims() {
    for as_robot in [plain as fn(RobotInput) -> RobotInput, reports_all] {
        for heard in [true, false] {
            let (before, robot, arrival) = arrived_for_update(core_with_service_points(), as_robot);
            let hold = arrival.signals[0].hold_ticket;
            let mut after = core_with_service_points();
            after.restore(through_the_ledger(&before, &[idle_at_sl(robot, as_robot)]));
            let inputs: Vec<RobotInput> = if heard {
                vec![idle_at_sl(robot, as_robot)]
            } else {
                Vec::new()
            };

            let first = after.begin_tick(&inputs);
            let signalled: Vec<Uuid> = first.signals.iter().map(|s| s.hold_ticket).collect();
            assert_eq!(signalled, vec![hold], "heard = {heard}");
            after.clock.advance(after.claim_window_ms).unwrap();
            let later = after.begin_tick(&inputs);
            assert!(later.dispatches.is_empty(), "{:?}", later.dispatches);
            after.finish_tick();

            assert_held(&mut after, robot, hold);
        }
    }
}

/// A fleet that died with the drive ended and the hold not yet bound waits for
/// no robot to claim the update: none holds any of it.
#[test]
fn a_restart_before_the_hold_was_bound_waits_for_no_claim() {
    fn not_free(mut robot: RobotInput) -> RobotInput {
        robot.available = robot.position.0 >= 0.0;
        robot
    }
    let (before, robot, arrival) = arrived_for_update(core_with_service_points(), not_free);
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);
    let mut after = core_with_service_points();
    after.restore(through_the_ledger(&before, &[idle_at_sl(robot, not_free)]));

    after.begin_tick(&[]);
    after.clock.advance(after.claim_window_ms).unwrap();
    after.begin_tick(&[]);
    after.finish_tick();
    assert_eq!(order_state(&after, "SW-OWN"), OrderState::Processing);

    let back = after.begin_tick(&[idle_at_sl(robot, plain)]);
    assert_eq!(back.signals.len(), 1, "{:?}", back.signals);
    assert_held(&mut after, robot, back.signals[0].hold_ticket);
}

/// A tripped breaker does not end the hold: the install's outcome or a person
/// does.
#[test]
fn a_tripped_breaker_leaves_the_hold() {
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
    let hold = arrival.signals[0].hold_ticket;
    let mut tripped = idle_at_sl(robot, plain);
    tripped.tripped = true;

    core.begin_tick(&[tripped]);
    core.finish_tick();

    assert_held(&mut core, robot, hold);
}

/// Orders held apart after the fleet kept dying leave an update's hold as it
/// stands: cancelled, it would free a robot that may be being installed.
#[test]
fn a_quarantine_leaves_the_hold() {
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
    let hold = arrival.signals[0].hold_ticket;
    let order = core.orders()[0].order().id().as_uuid();

    assert_eq!(core.quarantine_order(order).0, 0);

    assert_held(&mut core, robot, hold);
}

/// A world with no such service point, taken in by a restarted fleet, does not
/// end a hold: a held robot drives nowhere.
#[test]
fn a_world_without_the_service_point_leaves_the_hold() {
    let (before, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
    let hold = arrival.signals[0].hold_ticket;
    let (graph, zones) = line_world();
    let mut after = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    );
    after.restore(through_the_ledger(&before, &[idle_at_sl(robot, plain)]));
    after.reserve_world(parts_of(graph, zones));
    assert!(after.try_swap_world(&[idle_at_sl(robot, plain)]));
    after.finish_tick();

    assert_held(&mut after, robot, hold);
}

/// SL (service point) - A - M - B, a wait zone round M. A charger at B, or at
/// SL with `charger_at_sl`. With `one_way` the SL link runs from A alone. SL
/// is kept for another model to wait on, so a robot done there is moved off.
fn update_world(charger_at_sl: bool, one_way: bool) -> FleetCore {
    let (graph, zones) = update_site(one_way);
    let charger_at = if charger_at_sl { -10.0 } else { 20.0 };
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
    .with_charger(dock_at(charger_at))
    .with_energy_policy(0.3, 0.9);
    core.set_site_policy(SitePolicy {
        work_done: WorkDone::Stay,
        charge_done: ChargeDone::Stay,
        ..SitePolicy::default()
    });
    core
}

fn dock_at(x: f64) -> Box<dyn ChargerPort> {
    Box::new(StubCharger::new("dock", (x, 0.0), 7_000.0))
}

/// The network and zones of [`update_world`].
fn update_site(one_way: bool) -> (RouteGraph, Vec<Zone>) {
    let mut park = node("SL", -10.0, 0.0);
    park.service_point = true;
    park.wait_models = vec!["another".to_owned()];
    let nodes = vec![
        park,
        node("A", 0.0, 0.0),
        node("M", 10.0, 0.0),
        node("B", 20.0, 0.0),
    ];
    let mut links = vec![link("ASL", "A", "SL")];
    if !one_way {
        links.push(link("SLA", "SL", "A"));
    }
    links.extend(two_way("AM", "A", "M"));
    links.extend(two_way("MB", "M", "B"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut wait = square_zone("ZM", 5.0, 15.0);
    wait.tags = vec![ZoneTaxonomy::Wait];
    (graph, vec![wait])
}

/// Ticks `core` with `inputs` for a few ticks and says what would move
/// `robot`: a task sent to it, a task cancelled on it, or a move or charge the
/// fleet holds for it.
fn moves_of(core: &mut FleetCore, robot: Uuid, inputs: &[RobotInput]) -> Vec<String> {
    let mut moves = Vec::new();
    for _ in 0..3 {
        let decision = core.begin_tick(inputs);
        moves.extend(
            decision
                .dispatches
                .iter()
                .filter(|d| d.robot_id == robot)
                .map(|d| format!("dispatch {}", d.spec.task_type)),
        );
        moves.extend(
            decision
                .interrupts
                .iter()
                .filter(|i| i.robot_id == robot)
                .map(|i| format!("interrupt {:?}", i.interrupt)),
        );
        moves.extend(core.own_move_of(robot).map(str::to_owned));
        if core.charging_robots().contains(&robot) {
            moves.push("charge".to_owned());
        }
        core.finish_tick();
    }
    moves
}

fn assert_stays(core: &mut FleetCore, robot: Uuid, inputs: &[RobotInput]) {
    assert_eq!(moves_of(core, robot, inputs), Vec::<String>::new());
}

/// Ends the hold, after which the same site moves the robot: what stood it
/// still was the hold.
fn assert_moved_once_installed(
    core: &mut FleetCore,
    robot: Uuid,
    hold: Uuid,
    inputs: &[RobotInput],
) {
    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
    core.finish_tick();
    assert!(!moves_of(core, robot, inputs).is_empty());
}

/// New work, named for the robot or not, waits while the robot is held.
#[test]
fn a_held_robot_is_given_no_work() {
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), plain);
    let hold = arrival.signals[0].hold_ticket;
    let (free, _) = nav_mission_to("B");
    core.submit_mission(free).unwrap();
    core.submit_console_order(
        probe_host_interface::HostOrder::moving("MV-1", "B").pinned_to(Some("AMR-1".to_owned())),
        &[idle_at_sl(robot, plain)],
    );
    let inputs = [idle_at_sl(robot, plain)];

    assert_stays(&mut core, robot, &inputs);
    assert_moved_once_installed(&mut core, robot, hold, &inputs);
}

#[test]
fn a_held_robot_is_not_sent_to_charge() {
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), plain);
    let hold = arrival.signals[0].hold_ticket;
    let mut low = idle_at_sl(robot, plain);
    low.battery = 0.1;
    let inputs = [low];

    assert_stays(&mut core, robot, &inputs);
    assert_moved_once_installed(&mut core, robot, hold, &inputs);
}

/// Sent to wait neither as a robot done with its work nor as one done
/// charging on the charger it stands on.
#[test]
fn a_held_robot_is_not_sent_to_a_wait_node() {
    for (work_done, charge_done) in [
        (WorkDone::WaitNode, ChargeDone::Stay),
        (WorkDone::Stay, ChargeDone::WaitNode),
    ] {
        let charged = charge_done == ChargeDone::WaitNode;
        let (mut core, robot, arrival) = arrived_for_update(update_world(charged, false), plain);
        let hold = arrival.signals[0].hold_ticket;
        core.set_site_policy(SitePolicy {
            charge_done,
            work_done,
            ..SitePolicy::default()
        });
        let inputs = [idle_at_sl(robot, plain)];

        assert_stays(&mut core, robot, &inputs);
        assert_moved_once_installed(&mut core, robot, hold, &inputs);
    }
}

/// A new world that drops SL: the robot is not driven off it ahead of the
/// swap.
#[test]
fn a_held_robot_is_not_moved_ahead_of_a_swap() {
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), plain);
    let hold = arrival.signals[0].hold_ticket;
    let (graph, zones) = line_world();
    core.reserve_world(parts_of(graph, zones));
    let inputs = [idle_at_sl(robot, plain)];

    assert_stays(&mut core, robot, &inputs);
    assert_moved_once_installed(&mut core, robot, hold, &inputs);
}

/// Another robot's work ends where the held robot stands: the held robot is
/// not moved aside for it.
#[test]
fn a_held_robot_is_not_moved_out_of_the_way() {
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), plain);
    let hold = arrival.signals[0].hold_ticket;
    let other = Uuid::new_v4();
    let (to_park, _) = nav_mission_to("SL");
    core.submit_mission(to_park).unwrap();
    let inputs = [
        idle_at_sl(robot, plain),
        with_serial(input(other, 10.0, 0.0, true), "AMR-2"),
    ];

    assert_stays(&mut core, robot, &inputs);
    assert_moved_once_installed(&mut core, robot, hold, &inputs);
}

/// Nudged off SL against its link, a held robot is not driven back onto the
/// network.
#[test]
fn a_held_robot_is_not_brought_back_onto_the_network() {
    fn announced(robot: RobotInput) -> RobotInput {
        handed_over(robot, CONTRACT_VERSION, &[])
    }
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, true), announced);
    let hold = arrival.signals[0].hold_ticket;
    let mut off = idle_at_sl(robot, announced);
    off.position = (-9.4, 0.0);
    off.theta = 0.0;
    let inputs = [off];
    core.begin_tick(&inputs);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();

    assert_stays(&mut core, robot, &inputs);
    assert_moved_once_installed(&mut core, robot, hold, &inputs);
}

/// `AMR-1` low on charge as it reaches SL.
fn low_on_arrival(mut robot: RobotInput) -> RobotInput {
    if robot.position.0 < 0.0 {
        robot.battery = 0.1;
    }
    robot
}

/// Runs the charge that took `robot` off as it arrived, up to the fleet ending
/// it at B, with no readiness on the way. Returns the charge task and the
/// frame in which the robot answers that the charge is ended.
fn charge_to_full(
    core: &mut FleetCore,
    robot: Uuid,
    arrival: &TickDecision,
    as_robot: fn(RobotInput) -> RobotInput,
) -> (Uuid, RobotInput) {
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);
    let drive = arrival.dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    let at_charger = |battery: f64| {
        let mut at = as_robot(with_serial(input(robot, 20.0, 0.0, true), "AMR-1"));
        at.battery = battery;
        at
    };

    let mut docked = at_charger(0.1);
    docked.task_events = drive_done(robot, drive);
    let decision = core.begin_tick(&[docked]);
    assert!(decision.signals.is_empty(), "{:?}", decision.signals);
    let charge = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(charge, robot);

    for battery in [0.5, 0.95] {
        let mut charging = at_charger(battery);
        charging.reported_executing = Some(charge);
        let decision = core.begin_tick(&[charging]);
        core.finish_tick();
        assert!(decision.signals.is_empty(), "{:?}", decision.signals);
    }

    let mut ended = at_charger(0.95);
    ended.task_events = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: charge,
        error: probe_fleet_interface::CANCELLED.into(),
        handshake: None,
        attempt: 0,
    }];
    (charge, ended)
}

/// The hold was taken where the robot stands, and it was sent nowhere else.
fn assert_held_in_place(core: &mut FleetCore, robot: Uuid, decision: &TickDecision) {
    assert_eq!(decision.signals.len(), 1, "{:?}", decision.signals);
    assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
    assert_eq!(core.own_move_of(robot), None);
    assert!(!core.charging_robots().contains(&robot));
    let hold = decision.signals[0].hold_ticket;
    assert_eq!(core.task_robot.get(&hold), Some(&robot));
}

/// An install needs power: a robot low as it arrives charges first, with no
/// readiness meanwhile, and is held where the charge ends, whether or not the
/// site sends a charged robot to wait.
#[test]
fn a_robot_low_on_arrival_charges_first_and_is_held_where_the_charge_ends() {
    for charge_done in [ChargeDone::Stay, ChargeDone::WaitNode] {
        let mut core = update_world(false, false);
        core.set_site_policy(SitePolicy {
            charge_done,
            work_done: WorkDone::Stay,
            ..SitePolicy::default()
        });
        let (mut core, robot, arrival) = arrived_for_update(core, low_on_arrival);
        let (_, ended) = charge_to_full(&mut core, robot, &arrival, plain);

        let decision = core.begin_tick(&[ended]);

        assert_held_in_place(&mut core, robot, &decision);
    }
}

/// A robot that names its last order after ending it, as a `VDA5050` one does,
/// holds no task by that word once the fleet knows the task ended.
#[test]
fn a_robot_that_keeps_naming_its_ended_charge_is_held() {
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), low_on_arrival);
    let (charge, mut ended) = charge_to_full(&mut core, robot, &arrival, plain);
    ended.reported_executing = Some(charge);

    let decision = core.begin_tick(&[ended]);

    assert_held_in_place(&mut core, robot, &decision);
}

/// A robot that reports all it runs is taken at its word: one still naming the
/// ended charge is not held until it lets go of it.
#[test]
fn a_robot_that_reports_all_and_still_names_its_charge_is_not_held_yet() {
    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), low_on_arrival);
    let (charge, mut ended) = charge_to_full(&mut core, robot, &arrival, reports_all);
    ended.reported_executing = Some(charge);
    let decision = core.begin_tick(&[ended.clone()]);
    assert!(decision.signals.is_empty(), "{:?}", decision.signals);

    ended.task_events = Vec::new();
    ended.reported_executing = None;
    let decision = core.begin_tick(&[ended]);

    assert_held_in_place(&mut core, robot, &decision);
}

/// An immediate stop leaves a held update as it stands: the robot is sent
/// nothing, readiness goes on, and the stop waits for the install.
#[test]
fn an_immediate_stop_waits_for_a_held_update() {
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
    let hold = arrival.signals[0].hold_ticket;

    assert!(core.begin_stop(true).is_empty());
    assert!(!core.stop_drained());
    let mission = core.missions()[0].id().as_uuid();
    assert_eq!(core.swap_blockers().missions, vec![mission]);
    core.clock.advance(SW_UPDATE_RESIGNAL_MS).unwrap();
    let next = core.begin_tick(&[idle_at_sl(robot, plain)]);
    core.finish_tick();
    assert_eq!(next.signals.len(), 1, "{:?}", next.signals);
    assert!(next.dispatches.is_empty(), "{:?}", next.dispatches);
    assert!(next.interrupts.is_empty(), "{:?}", next.interrupts);

    assert_held(&mut core, robot, hold);
    assert!(core.stop_drained());
}

/// A stop waits for a person where the install failed, and ends once the
/// update is cancelled.
#[test]
fn a_stop_ends_once_a_failed_update_is_cancelled() {
    for immediate in [true, false] {
        let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
        let hold = arrival.signals[0].hold_ticket;
        assert!(core.begin_stop(immediate).is_empty());
        let failed = UpdateOutcome::Failed("x".to_owned());
        assert!(core.settle_software_update(robot, "rel-9", hold, failed));
        core.finish_tick();
        assert!(!core.stop_drained(), "immediate = {immediate}");

        assert!(core.settle_software_update(robot, "rel-9", hold, UpdateOutcome::Cancelled));
        core.finish_tick();

        assert!(core.stop_drained(), "immediate = {immediate}");
    }
}

/// An immediate stop cancels an update whose robot is not held yet, driving or
/// arrived.
#[test]
fn an_immediate_stop_cancels_an_update_not_yet_held() {
    use probe_host_interface::{HostOrder, OrderIntent};

    fn not_free(mut robot: RobotInput) -> RobotInput {
        robot.available = robot.position.0 >= 0.0;
        robot
    }

    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-DRIVING",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    let robot = Uuid::new_v4();
    let start = with_serial(input(robot, 0.0, 0.0, true), "AMR-1");
    let drive = core.begin_tick(&[start]).dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    assert_eq!(core.begin_stop(true), vec![(robot, drive)]);
    core.finish_tick();
    assert!(core.stop_drained());
    core.begin_tick(&[cancelled_by_robot(robot, drive)]);
    core.finish_tick();
    assert_eq!(order_state(&core, "SW-DRIVING"), OrderState::Cancelled);

    let (mut core, _, arrival) = arrived_for_update(core_with_service_points(), not_free);
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);

    assert!(core.begin_stop(true).is_empty());
    core.finish_tick();

    assert_eq!(order_state(&core, "SW-OWN"), OrderState::Cancelled);
}

/// The upstream taking an update order back leaves a held robot to its
/// install.
#[test]
fn a_withdrawal_leaves_a_held_update() {
    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let robot = Uuid::new_v4();
    let hold = hold_for(&mut core, &host, robot, "SW-OWN");

    host.cancel("SW-OWN");
    let next = core.begin_tick(&[idle_at_sl(robot, plain)]);
    core.finish_tick();
    assert!(next.interrupts.is_empty(), "{:?}", next.interrupts);

    assert_held(&mut core, robot, hold);
}

/// `AMR-2` standing on the charger at B, taking no work.
fn on_the_charger(robot: Uuid) -> RobotInput {
    with_serial(input(robot, 20.0, 0.0, false), "AMR-2")
}

/// Low, with every charger it can use taken, a robot is not held: it waits
/// for one under the alarm, charges once one frees, and is then held under the
/// same ticket.
#[test]
fn a_low_robot_waits_for_a_charger_before_it_is_held() {
    let other = Uuid::new_v4();
    let (mut core, robot, arrival) = arrived_among(
        update_world(false, false),
        low_on_arrival,
        &[on_the_charger(other)],
    );
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);
    assert_eq!(core.update_hold_of(robot), None);
    let update = core.missions()[0].dag().tasks()[1].id().as_uuid();
    let low = || {
        let mut low = idle_at_sl(robot, plain);
        low.battery = 0.1;
        low
    };

    core.begin_tick(&[low(), on_the_charger(other)]);
    core.clock.advance(CHARGE_WAITING_AFTER_MS).unwrap();
    let waiting = core.begin_tick(&[low(), on_the_charger(other)]);
    assert!(waiting.signals.is_empty(), "{:?}", waiting.signals);
    assert!(alarm_on(&core, CHARGE_WAITING_CODE, robot));

    let freed = core.begin_tick(&[low()]);
    let (_, ended) = charge_to_full(&mut core, robot, &freed, plain);
    let held = core.begin_tick(&[ended]);
    assert_held_in_place(&mut core, robot, &held);
    assert_eq!(held.signals[0].hold_ticket, update);
}

/// With no charger on the site there is nothing to wait for. With one, a robot
/// whose charge the fleet does not know is not held either: an install needs
/// power, and nobody can say it has it. It is held once it says its charge.
#[test]
fn a_robot_is_held_with_no_charger_to_wait_for_or_once_its_charge_is_known() {
    fn unread(mut robot: RobotInput) -> RobotInput {
        if robot.position.0 < 0.0 {
            robot.battery = f64::NAN;
        }
        robot
    }

    let (_, _, arrival) = arrived_for_update(core_with_service_points(), low_on_arrival);
    assert_eq!(arrival.signals.len(), 1, "no charger on the site");

    let (mut core, robot, arrival) = arrived_for_update(update_world(false, false), unread);
    assert!(
        arrival.signals.is_empty(),
        "no reading: {:?}",
        arrival.signals
    );
    assert!(arrival.dispatches.is_empty(), "{:?}", arrival.dispatches);
    let says = with_serial(input(robot, -10.0, 0.0, true), "AMR-1");
    let decision = core.begin_tick(&[says]);
    assert_held_in_place(&mut core, robot, &decision);
}

/// A world swap reserved does not wait on a robot that waits to charge: it
/// charges once the new world is in.
#[test]
fn a_swap_does_not_wait_on_a_hold_that_waits_for_power() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = update_world(false, false);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-OWN",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    let robot = Uuid::new_v4();
    let start = with_serial(input(robot, 0.0, 0.0, true), "AMR-1");
    let drive = core.begin_tick(&[start]).dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    let (graph, zones) = update_site(false);
    let mut parts = parts_of(graph, zones);
    parts.chargers = vec![dock_at(20.0)];
    core.reserve_world(parts);
    let mut low = idle_at_sl(robot, plain);
    low.battery = 0.1;
    let mut arrived = low.clone();
    arrived.task_events = drive_done(robot, drive);
    core.begin_tick(&[arrived]);
    core.finish_tick();

    let next = core.begin_tick(&[low]);

    assert!(!core.world_reserved(), "the swap went through");
    assert!(next.signals.is_empty(), "{:?}", next.signals);
    assert!(core.charging_robots().contains(&robot));
}

/// A pause a held robot reports is not lifted while it is held, and is once
/// the hold ends.
#[test]
fn a_held_robot_is_not_resumed() {
    fn resumes(core: &mut FleetCore, robot: Uuid) -> bool {
        let mut paused = idle_at_sl(robot, plain);
        paused.paused = true;
        let mut resumed = false;
        for _ in 0..3 {
            core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
            let decision = core.begin_tick(std::slice::from_ref(&paused));
            resumed |= decision
                .interrupts
                .iter()
                .any(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume);
            core.finish_tick();
        }
        resumed
    }
    let (mut core, robot, arrival) = arrived_for_update(core_with_service_points(), plain);
    let hold = arrival.signals[0].hold_ticket;

    assert!(!resumes(&mut core, robot));
    assert_eq!(
        core.complete_software_update(robot, "rel-9", hold),
        Ok(true)
    );
    core.finish_tick();
    assert!(resumes(&mut core, robot));
}

/// A robot that says it carries a payload is not driven to a charger on that
/// update: it is held, and refuses the install itself.
#[test]
fn a_robot_that_says_it_carries_is_held_and_not_sent_to_charge() {
    fn low_and_laden(mut robot: RobotInput) -> RobotInput {
        if robot.position.0 < 0.0 {
            robot.battery = 0.1;
            robot.reported_load = Some(true);
        }
        robot
    }
    let (core, robot, arrival) = arrived_for_update(update_world(false, false), low_and_laden);

    assert!(arrival.dispatches.is_empty(), "{:?}", arrival.dispatches);
    assert_eq!(arrival.signals.len(), 1, "{:?}", arrival.signals);
    assert!(!core.charging_robots().contains(&robot));
}

/// The tick that takes the hold lifts no pause: a traffic pause the drive to
/// the service point ended under is not resumed once the robot is held.
#[test]
fn the_tick_that_holds_a_robot_does_not_resume_it() {
    let (mut core, robot, drive) = driving_for_update(core_with_service_points());
    core.paused.insert(robot);
    let mut arrived = idle_at_sl(robot, plain);
    arrived.paused = true;
    arrived.task_events = drive_done(robot, drive);

    let arrival = core.begin_tick(&[arrived]);

    assert_eq!(arrival.signals.len(), 1, "{:?}", arrival.signals);
    assert!(
        !arrival
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume),
        "{:?}",
        arrival.interrupts
    );
}

/// A graceful stop starts no install: an update whose robot waits for a
/// charger ends, for the stop starts no charge either.
#[test]
fn a_graceful_stop_ends_an_update_that_waits_for_power() {
    let other = Uuid::new_v4();
    let (mut core, robot, arrival) = arrived_among(
        update_world(false, false),
        low_on_arrival,
        &[on_the_charger(other)],
    );
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);

    assert!(core.begin_stop(false).is_empty());
    core.finish_tick();

    assert_eq!(order_state(&core, "SW-OWN"), OrderState::Cancelled);
    assert!(core.stop_drained());
    let next = core.begin_tick(&[idle_at_sl(robot, plain)]);
    assert!(next.signals.is_empty(), "{:?}", next.signals);
}

/// An update whose drive a graceful stop let finish ends on arrival, low or
/// not, with no readiness signalled.
#[test]
fn a_graceful_stop_ends_an_update_as_its_robot_arrives() {
    for battery in [0.1, 1.0] {
        let (mut core, robot, drive) = driving_for_update(update_world(false, false));
        assert!(core.begin_stop(false).is_empty(), "the drive goes on");
        assert!(!core.stop_drained());
        let mut arrived = idle_at_sl(robot, plain);
        arrived.battery = battery;
        arrived.task_events = drive_done(robot, drive);

        let arrival = core.begin_tick(&[arrived]);
        core.finish_tick();

        assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);
        assert_eq!(order_state(&core, "SW-OWN"), OrderState::Cancelled);
        assert!(core.stop_drained(), "battery = {battery}");
    }
}

/// Where a stop holds work not started, an update not held yet is kept with
/// it: it does not hold the stop back, and goes on once the fleet serves
/// again.
#[test]
fn a_stop_that_holds_unstarted_work_keeps_an_update_not_yet_held() {
    let (mut core, robot, drive) = driving_for_update(core_with_service_points());
    core.set_unstarted_on_stop(UnstartedOnStop::Hold);
    assert!(core.begin_stop(false).is_empty());
    let mut arrived = idle_at_sl(robot, plain);
    arrived.task_events = drive_done(robot, drive);
    let arrival = core.begin_tick(&[arrived]);
    core.finish_tick();
    assert!(arrival.signals.is_empty(), "{:?}", arrival.signals);
    assert!(core.stop_drained());

    core.resume_service();
    let next = core.begin_tick(&[idle_at_sl(robot, plain)]);

    assert_eq!(next.signals.len(), 1, "{:?}", next.signals);
}

/// Where a stop holds work not started, an update whose robot is still busy
/// does not set off once the robot is free: it is kept, and its drive goes out
/// when the fleet serves again.
#[test]
fn a_stop_that_holds_unstarted_work_sends_no_robot_to_its_update() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = core_with_service_points();
    core.set_unstarted_on_stop(UnstartedOnStop::Hold);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let robot = Uuid::new_v4();
    let at_start = |free| with_serial(input(robot, 0.0, 0.0, free), "AMR-1");
    host.submit(HostOrder::from_intent(
        "SW-OWN",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    let taken = core.begin_tick(&[at_start(false)]);
    core.finish_tick();
    assert!(taken.dispatches.is_empty(), "{:?}", taken.dispatches);

    assert!(core.begin_stop(false).is_empty());
    for _ in 0..3 {
        let free = core.begin_tick(&[at_start(true)]);
        core.finish_tick();
        assert!(free.dispatches.is_empty(), "{:?}", free.dispatches);
    }
    assert!(core.stop_drained());

    core.resume_service();
    let next = core.begin_tick(&[at_start(true)]);
    assert_eq!(next.dispatches.len(), 1, "{:?}", next.dispatches);
}

/// A payload the fleet remembers aboard does not stand in for a charge it does
/// not know: the robot is not held for an install until it says its charge.
#[test]
fn a_robot_remembered_laden_is_not_held_before_its_charge_is_known() {
    let (mut core, robot, task) = driving_for_update(update_world(false, false));
    core.laden.insert(robot);
    let at_sl = |events| RobotInput {
        battery: f64::NAN,
        battery_said: false,
        task_events: events,
        ..with_serial(input(robot, -10.0, 0.0, true), "AMR-1")
    };
    let mut signals = core.begin_tick(&[at_sl(drive_done(robot, task))]).signals;
    core.finish_tick();
    signals.extend(core.begin_tick(&[at_sl(Vec::new())]).signals);
    assert!(signals.is_empty(), "{signals:?}");
}

/// A low robot already where it is updated, with no way to a charger, is held
/// there: being low keeps new work from it, not the update.
#[test]
fn a_low_robot_already_at_its_service_point_is_held_there() {
    use probe_host_interface::{HostOrder, OrderIntent};
    let mut core = service_point_and_a_charger_no_route_reaches();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-OWN",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    let robot = Uuid::new_v4();
    let low = |events| RobotInput {
        battery: 0.1,
        task_events: events,
        ..with_serial(input(robot, -10.0, 0.0, true), "AMR-1")
    };
    let first = core.begin_tick(&[low(Vec::new())]);
    core.finish_tick();
    let mut signals = first.signals;
    for sent in first.dispatches {
        core.confirm_dispatch(sent.task_uuid, robot);
        signals.extend(
            core.begin_tick(&[low(drive_done(robot, sent.task_uuid))])
                .signals,
        );
        core.finish_tick();
    }
    assert_eq!(signals.len(), 1, "{signals:?}");
}

/// A world with the service point SL, and a charger no route reaches.
fn service_point_and_a_charger_no_route_reaches() -> FleetCore {
    let mut park = node("SL", -10.0, 0.0);
    park.service_point = true;
    let nodes = vec![park, node("A", 0.0, 0.0), node("FAR", 100.0, 0.0)];
    let graph = RouteGraph::from_nodes_and_links(nodes, &two_way("SLA", "SL", "A"));
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
    .with_charger(dock_at(100.0))
    .with_energy_policy(0.3, 0.9)
}

/// A charger no route reaches is none to wait for: the robot is held as on a
/// site with no charger.
#[test]
fn a_low_robot_no_route_takes_to_a_charger_is_held() {
    let core = service_point_and_a_charger_no_route_reaches();
    let (mut core, robot, arrival) = arrived_for_update(core, low_on_arrival);

    let mut low = idle_at_sl(robot, plain);
    low.battery = 0.1;
    let mut signals = arrival.signals;
    for _ in 0..3 {
        signals.extend(core.begin_tick(&[low.clone()]).signals);
        core.finish_tick();
    }

    assert_eq!(signals.len(), 1, "{signals:?}");
    assert!(core.update_hold_of(robot).is_some());
}
