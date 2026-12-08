use super::super::tests::{
    core_with_world, full_fidelity, input, nav_mission_to, on_boot, stop_sent, task_mismatch,
    transport_order,
};
use super::super::{DEFAULT_TICK_DT_MS, ENDED_TASK_GRACE_MS, Uuid};

/// A robot still on work that ended is told to stop, once; one that keeps
/// reporting it past the grace is for a person (ADR-051).
#[test]
fn a_robot_still_on_ended_work_is_told_to_stop_then_a_person() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let ended = Uuid::new_v4();
    core.note_ended_tasks([ended]);
    let mut on_it = input(robot, 0.0, 0.0, false);
    on_it.reported_task = Some(ended);

    let first = core.begin_tick(std::slice::from_ref(&on_it));
    assert!(stop_sent(&first, robot, ended), "the robot is told to stop");
    assert_eq!(task_mismatch(&core, robot), None);
    let again = core.begin_tick(std::slice::from_ref(&on_it));
    assert!(
        !stop_sent(&again, robot, ended),
        "told once, not every tick"
    );

    let ticks = ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS + 1;
    for _ in 0..ticks {
        core.begin_tick(std::slice::from_ref(&on_it));
    }
    assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
}

/// A robot that went quiet still shows its last report, from before the
/// stop: it is not called a person's past the grace while unheard, and is
/// told to stop again once heard, the grace counted from then.
#[test]
fn a_quiet_robot_on_ended_work_is_judged_once_heard_again() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let ended = Uuid::new_v4();
    core.note_ended_tasks([ended]);
    let mut on_it = input(robot, 0.0, 0.0, false);
    on_it.reported_task = Some(ended);
    assert!(stop_sent(
        &core.begin_tick(std::slice::from_ref(&on_it)),
        robot,
        ended
    ));

    let mut quiet = on_it.clone();
    quiet.silent = true;
    let ticks = ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS + 1;
    for _ in 0..ticks {
        core.begin_tick(std::slice::from_ref(&quiet));
    }
    assert_eq!(
        task_mismatch(&core, robot),
        None,
        "not judged while unheard"
    );

    let heard = core.begin_tick(std::slice::from_ref(&on_it));
    assert!(stop_sent(&heard, robot, ended), "told again once heard");
    assert_eq!(task_mismatch(&core, robot), None);
    for _ in 0..ticks {
        core.begin_tick(std::slice::from_ref(&on_it));
    }
    assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
}

/// A robot whose link dropped as it was told to stop keeps sending
/// nothing new: short of the offline threshold it is not yet silent, and
/// its report is still the one from before the stop. It is not taken for
/// one that kept its task however long that lasts; the grace starts with
/// the first report after the stop.
#[test]
fn a_robot_unheard_since_it_was_told_to_stop_is_not_a_person_s_yet() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let ended = Uuid::new_v4();
    core.note_ended_tasks([ended]);
    let mut on_it = input(robot, 0.0, 0.0, false);
    on_it.reported_task = Some(ended);
    on_it.handover.heard_wall_ms = Some(1_000);
    assert!(stop_sent(
        &core.begin_tick(std::slice::from_ref(&on_it)),
        robot,
        ended
    ));

    let ticks = ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS + 2;
    for _ in 0..2 * ticks {
        core.begin_tick(std::slice::from_ref(&on_it));
    }
    assert_eq!(task_mismatch(&core, robot), None, "nothing heard since");

    for k in 0..ticks {
        on_it.handover.heard_wall_ms = Some(2_000 + i64::try_from(k).unwrap());
        core.begin_tick(std::slice::from_ref(&on_it));
    }
    assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
}

/// A robot with work out is not free, whatever its last report says: a
/// report a frame behind the acceptance still reads idle, and work decided
/// for it then took over the route it drives.
#[test]
fn a_robot_with_work_out_takes_no_other_work() {
    let mut core = core_with_world();
    let (first, first_task) = nav_mission_to("B");
    let (second, _) = nav_mission_to("B");
    core.submit_mission(first).unwrap();
    let robot = Uuid::new_v4();
    let reads_idle = input(robot, 0.0, 0.0, true);
    let decision = core.begin_tick(std::slice::from_ref(&reads_idle));
    assert!(
        decision
            .dispatches
            .iter()
            .any(|d| d.task_uuid == first_task)
    );
    core.confirm_dispatch(first_task, robot);
    core.finish_tick();
    let route = core.route_of(robot).map(<[String]>::to_vec);
    assert!(route.is_some());

    core.submit_mission(second).unwrap();
    let decision = core.begin_tick(std::slice::from_ref(&reads_idle));
    assert!(
        decision.dispatches.iter().all(|d| d.robot_id != robot),
        "other work for a robot with work out"
    );
    assert_eq!(core.route_of(robot).map(<[String]>::to_vec), route);
    core.finish_tick();
}

/// A robot that reports running nothing, while the fleet remembers it on
/// a task that ended, is not on that task: a robot started afresh after
/// its work was cancelled. It is not told to stop, no alarm stands, and
/// the memory is let go.
#[test]
fn a_robot_running_nothing_is_not_held_to_an_ended_task_the_fleet_remembers() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let ended = Uuid::new_v4();
    core.note_ended_tasks([ended]);
    let mut fresh = on_boot(full_fidelity(robot, 0.0), "b3", Some("b3"));
    fresh.available = false;
    fresh.reported_task = Some(ended);

    let first = core.begin_tick(std::slice::from_ref(&fresh));
    assert!(!stop_sent(&first, robot, ended));
    assert_eq!(first.released, vec![(robot, ended)]);
    for _ in 0..=(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&fresh));
    }
    assert_eq!(task_mismatch(&core, robot), None);
}

/// A robot whose state is full fidelity and that reports running a task
/// that ended is on it: it is told to stop, then is a person's.
#[test]
fn a_full_fidelity_robot_still_on_ended_work_is_told_to_stop_then_a_person() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let ended = Uuid::new_v4();
    core.note_ended_tasks([ended]);
    let mut on_it = full_fidelity(robot, 0.0);
    on_it.available = false;
    on_it.reported_task = Some(ended);
    on_it.reported_executing = Some(ended);

    let first = core.begin_tick(std::slice::from_ref(&on_it));
    assert!(stop_sent(&first, robot, ended), "the robot is told to stop");
    assert!(first.released.is_empty(), "the robot is on it");
    for _ in 0..=(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&on_it));
    }
    assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
}

/// A finished order's id retires it only once it is finished: an id named
/// early, while the order still runs, keeps it.
#[test]
fn a_live_order_named_as_committed_stays() {
    let mut core = core_with_world();
    core.retire_on_commit();
    core.submit_order(transport_order(), "MES-LIVE").unwrap();
    let order = core.orders()[0].order().id().as_uuid();
    core.retire_finished(&[order]);
    assert_eq!(core.orders().len(), 1);
    assert_eq!(core.missions().len(), 1);
}
