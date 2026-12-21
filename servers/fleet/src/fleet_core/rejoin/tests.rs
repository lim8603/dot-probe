use super::super::tests::{
    facing_back, handed_over, input, nav_mission_to, rejoin_core, rejoins_to, through_the_ledger,
    tick,
};
use super::super::{
    CONTRACT_VERSION, FleetCore, HeldRoute, HeldRouteReport, Interrupt, REJOIN_AFTER_AUTO_MS,
    RobotInput, RobotRunState, Uuid,
};
use crate::task::RouteSent;
use probe_fleet_interface::ReleaseHeld;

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

/// A rejoin under way, read back by a restarted fleet from a row that kept
/// its node and none of what its route was sent with: the name the fleet
/// works out is not the one the robot gives, so the robot is asked for its
/// route. Returns the restarted core, the rejoining robot's frame off every
/// node and link, and its task.
fn rejoin_restored_from_an_older_row(robot: Uuid) -> (FleetCore, RobotInput, Uuid) {
    let mut before = rejoin_core(None);
    let at = facing_back(robot, (10.9, 0.0), CONTRACT_VERSION);
    tick(&mut before, std::slice::from_ref(&at));
    before.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut before, std::slice::from_ref(&at));
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    assert_eq!(rejoin.spec.route, ["B"]);
    let task = rejoin.task_uuid;
    before.confirm_dispatch(task, robot);
    let way = RouteSent::of(&rejoin.spec);
    let mut driving = at;
    driving.available = false;
    driving.run_state = RobotRunState::Navigating;
    driving.reported_task = Some(task);
    driving.reported_executing = Some(task);
    driving.route_next = Some(0);
    driving.release = Some(ReleaseHeld::dispatched(0));
    driving.drive.speed = 0.5;
    driving.held_route = Some(HeldRouteReport {
        route: Some(HeldRoute {
            attempt: rejoin.spec.attempt,
            hash: way.hash(&rejoin.spec.route),
            layout: way.layout.clone(),
            starts_on_link: way.starts_on_link,
            rejoin: way.rejoin,
        }),
    });
    tick(&mut before, std::slice::from_ref(&driving));

    let mut snapshot = through_the_ledger(&before, std::slice::from_ref(&driving));
    let mut kept_the_route = false;
    for row in &mut snapshot.fleet_state {
        if let Some(body) = row.body.as_object_mut() {
            kept_the_route |= body.contains_key("route");
            body.remove("route_sent");
        }
    }
    assert!(kept_the_route, "the row keeps the rejoin's node");
    let mut core = rejoin_core(None);
    core.restore(snapshot);
    (core, driving, task)
}

/// The node a rejoin drives onto stays the rejoining robot's while the fleet
/// asks the robot for its route: off every node and link, with a release
/// that reaches no further than the route's one node, nothing else of what
/// it reports says where it drives, and work is not let onto the node.
#[test]
fn a_rejoin_asked_for_its_route_holds_its_node_meanwhile() {
    let (rejoining, other) = (Uuid::new_v4(), Uuid::new_v4());
    let (mut core, driving, _) = rejoin_restored_from_an_older_row(rejoining);
    let robots = [
        driving,
        handed_over(input(other, 0.0, 0.0, true), CONTRACT_VERSION, &[]),
    ];
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).expect("a mission");

    for round in 0..3 {
        let d = tick(&mut core, &robots);
        assert!(core.route_of(rejoining).is_none(), "round {round}: asked");
        assert!(
            d.interrupts
                .iter()
                .any(|i| i.robot_id == rejoining && i.interrupt == Interrupt::SayRoute)
                || round > 0,
            "asked for its route: {d:?}"
        );
        let holds = core.holds_of_others(other, &robots);
        assert!(
            holds.holders_of("B", other).contains(&rejoining),
            "round {round}: the rejoin's node is held for it"
        );
        let onto_b = d.dispatches.iter().any(|sent| {
            sent.robot_id == other
                && sent
                    .spec
                    .released_until
                    .is_none_or(|until| until as usize >= 1)
        }) || d.interrupts.iter().any(|i| {
            i.robot_id == other
                && matches!(i.interrupt, Interrupt::Release { released_until, .. } if released_until >= 1)
        });
        assert!(!onto_b, "round {round}: work is let onto B: {d:?}");
        for sent in &d.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
        }
    }
}
