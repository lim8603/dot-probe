use super::super::tests::{
    alarm_on, announcing, cancelled_by_robot, core_on_line, core_with_world, facing_back,
    full_fidelity, input, line_graph, line_route, nav_mission_to, off_at, on_boot, rejoin_core,
    sent_to, task_mismatch, tick, with_upstream,
};
use super::super::traffic_bench::charge_trip;
use super::super::{
    BTreeSet, CONTRACT_VERSION, CancelKind, FleetCore, Interrupt, OrderState, ParkMove, ProbeEvent,
    REJOIN_AFTER_AUTO_MS, RobotInput, STRANDED_ON_LINK_CODE, TaskId, TaskState, Uuid, WaysTried,
};
use crate::mission::{Mission, MissionSpec};
use crate::place_check::PlaceMotion;
use crate::task::{Task, TaskDag};
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;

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

/// A failure one robot reports of the task another holds, as a copy it kept from before the
/// task went to that robot, on the same try, ends nothing of it. After a restart the mission
/// alone may name the robot that holds it. Nor does its answer spend a cancel out to the
/// other.
#[test]
fn a_failure_of_a_task_another_robot_holds_is_left() {
    for restarted in [false, true] {
        for error in ["path_failed", probe_fleet_interface::CANCELLED] {
            let mut core = core_with_world();
            let (mission, task) = nav_mission_to("B");
            let of = mission.id();
            core.submit_mission(mission).unwrap();
            let (holder, other) = (Uuid::new_v4(), Uuid::new_v4());
            core.confirm_dispatch(task, holder);
            if restarted {
                core.task_robot.remove(&task);
            }
            core.reroute_cancels.insert(task, BTreeSet::new());

            let mut says = full_fidelity(other, 20.0);
            says.task_events.push(RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: other,
                task_id: task,
                error: error.into(),
                handshake: None,
                attempt: 1,
            });
            tick(&mut core, &[says]);
            let state = core.find_task(task).map(Task::state);
            assert_eq!(state, Some(TaskState::Dispatched), "{restarted} {error}");
            assert_eq!(core.mission_robot.get(&of), Some(&holder));
            assert!(core.reroute_cancels.contains_key(&task), "{error}");
        }
    }
}

/// Nor is the task taken up by, or finished for, a robot other than the one a restart read
/// its mission back for, though no robot is known to have the task itself by then.
#[test]
fn a_task_of_a_mission_another_robot_holds_is_neither_taken_nor_completed() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let (holder, other) = (Uuid::new_v4(), Uuid::new_v4());
    core.confirm_dispatch(task, holder);
    core.task_robot.remove(&task);

    tick(&mut core, &[at_work(other, task)]);
    assert_eq!(core.robot_of_task(task), None);
    assert_eq!(task_mismatch(&core, other).as_deref(), Some("taken"));

    let mut finishes = full_fidelity(other, 20.0);
    finishes.reported_completed = vec![task];
    tick(&mut core, &[finishes]);
    let state = core.find_task(task).map(Task::state);
    assert_eq!(state, Some(TaskState::Dispatched));

    tick(&mut core, &[at_work(holder, task)]);
    assert_eq!(core.robot_of_task(task), Some(holder));
}

/// `robot` heard at work on `task`.
fn at_work(robot: Uuid, task: Uuid) -> RobotInput {
    RobotInput {
        available: false,
        reported_task: Some(task),
        reported_executing: Some(task),
        ..full_fidelity(robot, 0.0)
    }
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

/// A withdrawn order whose robot keeps driving is not withdrawn — the
/// cancel must reach the robot as an interrupt, and the robot say it let go.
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

    assert_eq!(core.orders()[0].order().state(), OrderState::Processing);
    assert_eq!(decision.interrupts.len(), 1);
    assert_eq!(decision.interrupts[0].robot_id, robot);
    assert!(matches!(
        decision.interrupts[0].interrupt,
        Interrupt::CancelTask { task_id } if task_id == task
    ));
    core.finish_tick();
    core.begin_tick(&[cancelled_by_robot(robot, task)]);
    assert_eq!(
        core.orders()[0].order().cancellation(),
        Some(CancelKind::InFlight)
    );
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

/// A robot stranded within reach of a node, the node along its axis, is
/// brought back onto it once its key has been on automatic long enough:
/// a rejoin whose route is that one node. No alarm stands while it waits or
/// drives, and the move ends on the node.
#[test]
fn a_robot_off_a_node_within_reach_is_brought_back_onto_it() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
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
    let on_b = facing_back(robot, (10.0, 0.0), CONTRACT_VERSION);
    let after = tick(&mut core, std::slice::from_ref(&on_b));
    assert!(after.dispatches.is_empty(), "{after:?}");
    assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
}

/// The window a person sets for robots not heard since a restart leaves a move
/// a heard robot came back without to be sent again when it would have been.
#[test]
fn the_restart_window_leaves_a_move_a_heard_robot_came_back_without() {
    for restart_window_ms in [200, 1_800_000] {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.set_restart_claim_window_ms(restart_window_ms);
        let robot = Uuid::new_v4();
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
        let back = full_fidelity(robot, 0.0);
        core.watch_lost_moves(std::slice::from_ref(&back));
        core.clock.advance(900).unwrap();
        core.watch_lost_moves(std::slice::from_ref(&back));
        assert_eq!(core.wait_moves[&robot].task, task, "{restart_window_ms}");
        core.clock.advance(100).unwrap();
        core.watch_lost_moves(std::slice::from_ref(&back));
        assert_ne!(core.wait_moves[&robot].task, task, "{restart_window_ms}");
    }
}

/// A move sent again to a robot that came back without it keeps off what it was sent round
/// before, and what the robot met on the ways it had tried is known of it still.
#[test]
fn a_lost_move_sent_again_remembers_the_ways_tried() {
    for charges in [false, true] {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        if charges {
            core.charge_assignments
                .insert(robot, charge_trip(task, "B"));
        } else {
            let wait = ParkMove {
                task,
                node: "B".to_owned(),
                accepted: true,
                keeps_off_ends: false,
                aside: false,
            };
            core.wait_moves.insert(robot, wait);
        }
        core.reroutes.insert(task, off_at(&["M"]));
        let tried = WaysTried {
            task,
            held_on: BTreeSet::from([("A".to_owned(), "M".to_owned())]),
            ..WaysTried::default()
        };
        core.ways_tried.insert(robot, tried.clone());

        let back = full_fidelity(robot, 0.0);
        core.watch_lost_moves(std::slice::from_ref(&back));
        core.clock.advance(1_000).unwrap();
        core.watch_lost_moves(std::slice::from_ref(&back));

        let again = if charges {
            core.charge_assignments[&robot].nav_task
        } else {
            core.wait_moves[&robot].task
        };
        assert_ne!(again, task, "charges {charges}");
        assert_eq!(core.reroutes.get(&again), Some(&off_at(&["M"])));
        assert!(!core.reroutes.contains_key(&task));
        assert_eq!(core.ways_tried[&robot].task, again);
        assert_eq!(core.ways_tried[&robot].held_on, tried.held_on);
    }
}

/// A robot that drives on with no word of the fleet's move has not lost it, however long
/// that takes. The window counts from where it stands.
#[test]
fn a_move_is_not_taken_for_lost_while_its_robot_drives() {
    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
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
    let mut says = full_fidelity(robot, 0.0);
    says.placing.motion = PlaceMotion::MovesUnsaid;
    for _ in 0..5 {
        core.watch_lost_moves(std::slice::from_ref(&says));
        core.clock.advance(900).unwrap();
    }
    says.placing.motion = PlaceMotion::Stands;
    core.watch_lost_moves(std::slice::from_ref(&says));
    core.clock.advance(900).unwrap();
    core.watch_lost_moves(std::slice::from_ref(&says));
    assert_eq!(core.wait_moves[&robot].task, task);
    core.clock.advance(100).unwrap();
    core.watch_lost_moves(std::slice::from_ref(&says));
    assert_ne!(core.wait_moves[&robot].task, task);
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
            aside: false,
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

/// A robot handed over on work the fleet does not hold, or another robot has, is told to
/// stand for a person, and the fleet does not let it go: it would drive that work on. Off
/// the work, it stands for nothing.
#[test]
fn a_robot_held_for_work_that_is_not_its_own_stands_until_it_is_off_it() {
    for taken in [false, true] {
        let mut core = core_with_world();
        let (mission, theirs) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        assert!(core.reconcile_binding(theirs, Uuid::new_v4()));
        let robot = Uuid::new_v4();
        let mut held = input(robot, 5.0, 0.0, false);
        held.reported_executing = Some(if taken { theirs } else { Uuid::new_v4() });
        held.reported_task = held.reported_executing;
        held.paused = true;
        let resumed = |core: &mut FleetCore, robots: &[_]| {
            (0..50).any(|_| sent_to(&tick(core, robots), robot, &Interrupt::Resume))
        };
        assert!(!resumed(&mut core, &[held.clone()]), "taken: {taken}");
        held.reported_executing = None;
        held.reported_task = None;
        assert!(resumed(&mut core, &[held]), "taken: {taken}");
    }
}

/// A robot that comes up anew says in one frame that it is on nothing and how the fleet's move
/// ended. The move is not lost: it goes by how it ended, and one that failed is not sent again
/// at once under another id.
#[test]
fn a_move_whose_robot_comes_up_anew_with_its_end_is_not_taken_for_lost() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let mut at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    at.capabilities.add(capability::FULL_FIDELITY_STATE);
    tick(&mut core, std::slice::from_ref(&at));
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, std::slice::from_ref(&at));
    let task = sent.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    let driving = RobotInput {
        reported_executing: Some(task),
        ..at.clone()
    };
    tick(&mut core, std::slice::from_ref(&driving));

    let mut back = announcing(on_boot(at, "b2", Some("b2")), "b2");
    back.task_events.push(RobotTaskEvent::TaskFailed {
        robot_id: robot,
        task_id: task,
        error: "blocked".to_owned(),
        attempt: 0,
        door: None,
        handshake: None,
    });
    let heard = tick(&mut core, std::slice::from_ref(&back));
    assert!(heard.dispatches.is_empty(), "{heard:?}");
    back.task_events.clear();
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let later = tick(&mut core, std::slice::from_ref(&back));
    assert!(later.dispatches.is_empty(), "it is refused: {later:?}");
    assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
}
