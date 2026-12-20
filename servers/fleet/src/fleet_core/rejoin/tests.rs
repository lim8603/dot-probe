use super::super::tests::{
    facing_back, handed_over, input, nav_mission_to, rejoin_core, rejoins_to, tick,
};
use super::super::{
    CONTRACT_VERSION, Interrupt, REJOIN_AFTER_AUTO_MS, RobotInput, RobotRunState, Uuid,
};

/// A robot turned back to automatic is moved only once it has been on
/// automatic [`REJOIN_AFTER_AUTO_MS`], counted afresh each time.
#[test]
fn a_rejoin_waits_for_the_key_to_have_been_on_automatic() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let mut at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    // Each tick moves the clock on by one interval before it judges.
    let step = core.clock.tick_interval_ms();
    tick(&mut core, std::slice::from_ref(&at));
    core.clock.advance(REJOIN_AFTER_AUTO_MS - 2 * step).unwrap();
    at.automatic = false;
    tick(&mut core, std::slice::from_ref(&at));
    at.automatic = true;
    let back = tick(&mut core, std::slice::from_ref(&at));
    assert!(
        back.dispatches.is_empty(),
        "just back on automatic: {back:?}"
    );
    core.clock.advance(REJOIN_AFTER_AUTO_MS - 2 * step).unwrap();
    let short = tick(&mut core, std::slice::from_ref(&at));
    assert!(short.dispatches.is_empty(), "{short:?}");
    assert_eq!(
        tick(&mut core, std::slice::from_ref(&at)).dispatches.len(),
        1
    );
}

/// Two robots stranded by one node are not both sent onto it in one tick:
/// the one sent first holds it, and the other waits.
#[test]
fn two_rejoins_onto_one_node_are_not_sent_in_one_tick() {
    let mut core = rejoin_core(None);
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        facing_back(a, (9.4, 0.3), CONTRACT_VERSION),
        facing_back(b, (9.4, -0.3), CONTRACT_VERSION),
    ];
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    assert_eq!(rejoins_to(&sent, a) + rejoins_to(&sent, b), 1, "{sent:?}");
}

/// Work dispatched in the tick a rejoin falls due, onto the rejoin's node,
/// and the rejoin are not both let reach the node: not in that tick, nor
/// in those after while the rejoin is under way, traffic holding the node
/// for it as its route's one node.
#[test]
fn work_onto_a_rejoin_node_and_the_rejoin_are_not_both_let_reach_it() {
    let mut core = rejoin_core(None);
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        facing_back(robot, (9.4, 0.0), CONTRACT_VERSION),
        handed_over(input(other, 0.0, 0.0, true), CONTRACT_VERSION, &[]),
    ];
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).expect("a mission");
    let sent = tick(&mut core, &robots);
    let reaching_b = sent
        .dispatches
        .iter()
        .filter(|d| {
            let until = d
                .spec
                .released_until
                .map_or(d.spec.route.len(), |u| u as usize + 1);
            d.spec.route.iter().take(until).any(|n| n == "B")
        })
        .count();
    assert!(reaching_b <= 1, "{sent:?}");
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    for dispatch in &sent.dispatches {
        core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
    }
    let mut robots = robots;
    robots[0].reported_executing = Some(rejoin.task_uuid);
    for _ in 0..3 {
        let later = tick(&mut core, &robots);
        assert!(
            !later.interrupts.iter().any(|i| i.robot_id == other
                && matches!(i.interrupt, Interrupt::Release { released_until, .. } if released_until >= 1)),
            "the work is let onto B while the rejoin drives there: {later:?}"
        );
    }
}

/// A robot that took its rejoin and is turned to manual before it gets
/// there still holds the move: the fleet forgets it and tells the robot to
/// stop it, so it does not drive it on once back on automatic, onto a node
/// the fleet no longer holds for it.
#[test]
fn a_taken_rejoin_dropped_on_manual_is_stopped() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let mut at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    tick(&mut core, std::slice::from_ref(&at));
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, std::slice::from_ref(&at));
    let task = sent.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    at.reported_task = Some(task);
    at.reported_executing = Some(task);
    at.run_state = RobotRunState::Navigating;
    at.available = false;
    at.automatic = false;
    let stopped = (0..2).any(|_| {
        tick(&mut core, std::slice::from_ref(&at))
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: task })
    });
    assert!(core.rejoin_moves.is_empty());
    assert!(stopped, "the robot is told to stop the move it holds");
}

/// A robot unheard for a while is not counted on automatic meanwhile: its
/// key may have been turned to manual and back. Heard again on automatic,
/// it waits [`REJOIN_AFTER_AUTO_MS`] afresh before it is brought back.
#[test]
fn a_rejoin_waits_afresh_after_the_robot_was_unheard() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let on_a = facing_back(robot, (0.0, 0.0), CONTRACT_VERSION);
    tick(&mut core, std::slice::from_ref(&on_a));
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let unheard = RobotInput {
        silent: true,
        available: false,
        ..on_a
    };
    tick(&mut core, &[unheard]);
    let back = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    let first = tick(&mut core, std::slice::from_ref(&back));
    assert_eq!(rejoins_to(&first, robot), 0, "{first:?}");
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let settled = tick(&mut core, std::slice::from_ref(&back));
    assert_eq!(rejoins_to(&settled, robot), 1, "{settled:?}");
}
