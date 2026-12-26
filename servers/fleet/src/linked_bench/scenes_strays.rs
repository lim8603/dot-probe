//! The scenes of a robot that moves with no order of the fleet's.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use probe_vda_robot::message::ActionStatus;
use uuid::Uuid;

use super::robot::OurRobot;
use super::scenes_places::{FAR, before_the_crossing, crossing, kept_off_the_crossing, ours_at};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::{BenchRobot, Strays};
use super::{Bench, Log};
use crate::clock;

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How soon a robot that says it has no work is found out: its grace, and the time it is
/// watched for.
const FOUND_WITHIN: Duration = Duration::from_secs(35);
/// The end of the [`crossing`] a robot goes off from, 40 m before the crossing itself.
const ASIDE: (f64, f64) = (FAR.0 - 40.0, FAR.1);
/// Away from every way there is, and the way back.
const OFF: Strays = Strays {
    by: (0.0, 0.8),
    heeds: true,
};
const BACK: Strays = Strays {
    by: (0.0, -0.8),
    heeds: false,
};

/// The first robot at [`ASIDE`] and another before the crossing, both known and heard for
/// longer than any grace.
async fn both_standing(first: Arc<dyn BenchRobot>, log: Arc<Log>) -> (Bench, VdaRobot) {
    let other = before_the_crossing(FAR, &log);
    let robots = vec![first, Arc::new(other.clone()) as Arc<dyn BenchRobot>];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    for robot in bench.robots.clone() {
        bench.knows(&*robot);
    }
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(40)).await;
    (bench, other)
}

fn vda(log: &Arc<Log>) -> VdaRobot {
    VdaRobot::new(&VdaSpec::new("VDA-01", ASIDE), log)
}

fn ours(log: &Arc<Log>) -> OurRobot {
    ours_at(ASIDE, log)
}

/// What the alarm says of `robot`'s work that it moves on its own.
fn found_out(bench: &Bench, id: Uuid) -> Option<String> {
    let run = bench.run.as_ref().expect("a fleet runs");
    let robot = id.to_string();
    let mut alarms = run.fleet.active_alarms();
    let alarm = alarms.find(|a| {
        a.code.as_str() == "robot_task_mismatch"
            && a.source == robot
            && a.params.contains_key("moved_m")
    });
    let stopped = run.fleet.is_stopped_uncommanded(id);
    assert_eq!(alarm.is_some(), stopped, "what it is refused work for");
    Some(alarm?.params["variant"].clone())
}

/// Lets a second pass and returns whether `robot` stood through it.
async fn stands(bench: &mut Bench, robot: &dyn BenchRobot) -> bool {
    let was = robot.standing();
    bench.pass(Duration::from_secs(1)).await;
    was == robot.standing()
}

fn pinned(order: &str, robot: &dyn BenchRobot, to: &str) -> HostOrder {
    let serial = robot.declaration().serial_number;
    HostOrder::moving(order, to).pinned_to(Some(serial))
}

/// `robot` goes `off` on its own, and is stopped. It stands under the alarm, gets no work
/// and stops nobody else, until `by_hand` has it say that a person drives it. The person
/// brings it back, and it does its work once it is on automatic again.
async fn stopped_until_a_person_has_it(
    (mut bench, other): (Bench, VdaRobot),
    robot: Arc<dyn BenchRobot>,
    by_hand: impl Fn(bool),
    off: impl Fn(Option<Strays>),
) {
    bench.may_accuse = true;
    off(Some(OFF));
    let id = robot.id();
    bench
        .until(FOUND_WITHIN, "it is found out", |b| {
            found_out(b, id).as_deref() == Some("no_task")
        })
        .await;
    bench.pass(Duration::from_secs(5)).await;
    assert!(stands(&mut bench, &*robot).await, "it took the pause");
    let stood = robot.standing();
    bench.submit(pinned("O-1", &*robot, "A"));
    bench.submit(pinned("O-2", &other, "C"));
    bench
        .until(PATIENCE, "the other does its work", |b| {
            b.is_completed("O-2")
        })
        .await;
    bench.pass(Duration::from_mins(1)).await;
    assert_eq!(robot.standing(), stood, "nothing lets it go");
    assert_eq!(found_out(&bench, id).as_deref(), Some("no_task"));

    by_hand(true);
    bench
        .until(PATIENCE, "the alarm is down", |b| {
            found_out(b, id).is_none()
        })
        .await;
    bench.may_accuse = false;
    off(Some(BACK));
    bench
        .until(PATIENCE, "it is back", |_| robot.standing().1 <= ASIDE.1)
        .await;
    off(None);
    bench.pass(Duration::from_secs(5)).await;
    by_hand(false);
    bench.pass(Duration::from_millis(400)).await;
    assert!(
        !bench.is_completed("O-1"),
        "the key alone does not set it off"
    );
    bench
        .until(PATIENCE, "it does its work", |b| b.is_completed("O-1"))
        .await;
}

/// A robot that says it has no order goes off, saying that it stands, or no speed at all.
#[tokio::test(start_paused = true)]
async fn a_vda_robot_that_goes_off_on_its_own_is_stopped() {
    for speed_unsaid in [false, true] {
        let log = Log::new();
        let robot = vda(&log);
        if speed_unsaid {
            robot.leaves_out_its_speed();
        }
        let bench = both_standing(Arc::new(robot.clone()), log).await;
        let by_hand = |yes| robot.is_driven_by_hand(yes);
        let off = |strays| robot.strays(strays);
        stopped_until_a_person_has_it(bench, Arc::new(robot.clone()), by_hand, off).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_robot_of_ours_that_goes_off_on_its_own_is_stopped() {
    let log = Log::new();
    let robot = ours(&log);
    let bench = both_standing(Arc::new(robot.clone()), log).await;
    let by_hand = |yes| robot.is_driven_by_hand(yes);
    let off = |strays| robot.strays(strays);
    stopped_until_a_person_has_it(bench, Arc::new(robot.clone()), by_hand, off).await;
}

/// The place of a robot is not believed until a person has seen to it, and it goes off on
/// its own, saying how fast. Its place tells nothing of that, and its own word is enough.
#[tokio::test(start_paused = true)]
async fn a_robot_in_doubt_that_goes_off_on_its_own_is_stopped() {
    let log = Log::new();
    let robot = ours(&log);
    let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
    bench.may_accuse = true;
    for _ in 0..3 {
        robot.says_it_is_at(Some((ASIDE.0, ASIDE.1 - 30.0)));
        bench.pass(Duration::from_secs(2)).await;
        robot.says_it_is_at(None);
        bench.pass(Duration::from_secs(2)).await;
    }
    robot.strays(Some(OFF));
    bench
        .until(FOUND_WITHIN, "it is found out", |b| {
            found_out(b, robot.id()).as_deref() == Some("no_task")
        })
        .await;
    bench.pass(Duration::from_secs(5)).await;
    assert!(stands(&mut bench, &robot).await, "it took the pause");
}

/// A robot says it has ended the order it was told to cancel, and drives on.
#[tokio::test(start_paused = true)]
async fn a_robot_that_drives_on_after_the_cancel_it_answered_is_stopped() {
    let log = Log::new();
    let robot = vda(&log);
    let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
    bench.submit(pinned("O-1", &robot, "X"));
    bench
        .until(PATIENCE, "it is under way", |_| {
            robot.standing().0 > ASIDE.0 + 5.0
        })
        .await;
    bench.withdraw("O-1");
    bench
        .until(PATIENCE, "it says the order is given up", |_| {
            let actions = robot.events().instant_action_states;
            actions.iter().any(|a| {
                a.action_type == "cancelOrder" && a.action_status == ActionStatus::Finished
            })
        })
        .await;
    robot.strays(Some(OFF));
    bench.may_accuse = true;
    bench
        .until(FOUND_WITHIN, "it is found out", |b| {
            found_out(b, robot.id()).is_some()
        })
        .await;
    bench.pass(Duration::from_secs(5)).await;
    assert!(stands(&mut bench, &robot).await);
}

/// A robot that stops only on nodes is told to cancel, and is held up for a while on its way
/// to the next, by a person or by nothing it tells of. It goes on there, and is not taken for
/// one that drives with no order.
#[tokio::test(start_paused = true)]
async fn a_robot_held_up_on_its_way_to_stop_is_let_go_on() {
    for speed_unsaid in [false, true] {
        let log = Log::new();
        let spec = VdaSpec {
            cancels_at_node: true,
            ..VdaSpec::new("VDA-01", ASIDE)
        };
        let robot = VdaRobot::new(&spec, &log);
        if speed_unsaid {
            robot.leaves_out_its_speed();
        }
        let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
        bench.submit(pinned("O-1", &robot, "X"));
        bench
            .until(PATIENCE, "it is under way", |_| {
                robot.standing().0 > ASIDE.0 + 5.0
            })
            .await;
        bench.withdraw("O-1");
        bench.pass(Duration::from_secs(2)).await;
        robot.pause_by_hand(true);
        bench.pass(Duration::from_secs(45)).await;
        robot.pause_by_hand(false);
        while (robot.standing().0 - FAR.0).abs() > 0.5 {
            bench.tick().await;
            assert_eq!(found_out(&bench, robot.id()), None);
        }
        bench.pass(Duration::from_secs(20)).await;
        assert_eq!(found_out(&bench, robot.id()), None);
        let gone = [ASIDE, FAR].map(|at| robot.standing().0 - at.0);
        assert!(gone[1].abs() < 0.5, "it stands at the node: {gone:?}");
    }
}

/// A robot says it took the pause, and drives on over the crossing. The alarm stays, and
/// no other is let onto the crossing while the robot is on its way there.
#[tokio::test(start_paused = true)]
async fn a_robot_that_does_not_stand_for_its_pause_has_its_way_kept_clear() {
    let log = Log::new();
    let robot = vda(&log);
    robot.leaves_out_its_speed();
    let (mut bench, other) = both_standing(Arc::new(robot.clone()), log).await;
    bench.may_accuse = true;
    robot.strays(Some(Strays {
        by: (0.3, 0.0),
        heeds: false,
    }));
    bench
        .until(FOUND_WITHIN, "it is found out", |b| {
            found_out(b, robot.id()).is_some()
        })
        .await;
    bench.submit(pinned("O-2", &other, "C"));
    while robot.standing().0 < FAR.0 {
        kept_off_the_crossing(&mut bench, &other, Duration::from_secs(1)).await;
        assert!(found_out(&bench, robot.id()).is_some());
        assert!(robot.events().paused, "it says it stands for it");
    }
    let from = clock::now();
    bench
        .until(PATIENCE, "the other goes on behind it", |b| {
            b.is_completed("O-2")
        })
        .await;
    assert!(clock::since(from) < Duration::from_mins(2));
}

/// The fleet is started anew while a robot stands stopped for moving on its own. The next
/// run knows no more of who is at the robot than the one before: it stands under the alarm
/// and gets no work until a person has it, at its key or from the console.
#[tokio::test(start_paused = true)]
async fn a_robot_stopped_for_it_waits_for_a_person_across_a_restart() {
    for at_its_key in [true, false] {
        let log = Log::new();
        let robot = ours(&log);
        let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
        bench.may_accuse = true;
        // Along its way, where it can take its work from.
        let by = (0.1, 0.0);
        robot.strays(Some(Strays { by, heeds: true }));
        bench
            .until(FOUND_WITHIN, "it is found out", |b| {
                found_out(b, robot.id()).is_some()
            })
            .await;
        bench.pass(Duration::from_secs(5)).await;
        for _ in 0..2 {
            bench.cut_fleet();
            bench.pass(Duration::from_secs(2)).await;
            bench.start_fleet().await;
            bench.pass(Duration::from_secs(15)).await;
        }
        let stood = robot.standing();
        bench.submit(pinned("O-1", &robot, "X"));
        for _ in 0..60 {
            bench.pass(Duration::from_secs(1)).await;
            assert_eq!(robot.standing(), stood, "nothing lets it go");
            let told = found_out(&bench, robot.id());
            assert_eq!(told.as_deref(), Some("no_task"));
        }
        robot.strays(None);
        if at_its_key {
            robot.is_driven_by_hand(true);
            bench.pass(Duration::from_secs(5)).await;
            assert_eq!(found_out(&bench, robot.id()), None);
            robot.is_driven_by_hand(false);
        } else {
            let released = bench.fleet().release_breaker(robot.id()).await;
            released.expect("there is something to release");
        }
        bench
            .until(PATIENCE, "it does its work", |b| b.is_completed("O-1"))
            .await;
        assert_eq!(found_out(&bench, robot.id()), None);
    }
}

/// A person turns the key to manual and drives off, and the robot says so a little late.
/// Nobody is called for it, and nothing stops the person.
#[tokio::test(start_paused = true)]
async fn a_robot_that_says_a_little_late_that_a_person_drives_it_is_left_alone() {
    for late in [0, 1, 2].map(Duration::from_secs) {
        let log = Log::new();
        let robot = vda(&log);
        let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
        robot.strays(Some(OFF));
        bench.pass(late).await;
        robot.is_driven_by_hand(true);
        bench.pass(Duration::from_secs(20)).await;
        assert!(!robot.events().paused);

        let log = Log::new();
        let robot = ours(&log);
        let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
        robot.strays(Some(OFF));
        bench.pass(late).await;
        robot.is_driven_by_hand(true);
        bench.pass(Duration::from_secs(20)).await;
        assert!(!robot.says().paused);
    }
}

/// The robot has no key to turn, or none that is told of. A person who has seen to it lets
/// it go from the console, and it does its work. Going off again, it is found out again.
#[tokio::test(start_paused = true)]
async fn a_person_lets_a_stopped_robot_go_without_its_key() {
    let log = Log::new();
    let robot = ours(&log);
    let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
    bench.may_accuse = true;
    // Off the end of the way each time, along it.
    for (order, by) in [("O-1", (0.1, 0.0)), ("O-2", (-0.1, 0.0))] {
        robot.strays(Some(Strays { by, heeds: true }));
        bench
            .until(FOUND_WITHIN, "it is found out", |b| {
                found_out(b, robot.id()).is_some()
            })
            .await;
        bench.pass(Duration::from_secs(5)).await;
        assert!(stands(&mut bench, &robot).await);
        robot.strays(None);
        bench.pass(Duration::from_secs(5)).await;

        let released = bench.fleet().release_breaker(robot.id()).await;
        let released = released.expect("there is something to release");
        assert_eq!(released.held_for, ["uncommanded"]);
        bench.submit(pinned(order, &robot, "X"));
        bench
            .until(PATIENCE, "it does its work", |b| b.is_completed(order))
            .await;
        assert_eq!(found_out(&bench, robot.id()), None);
        let none = bench.fleet().release_breaker(robot.id()).await;
        assert!(none.is_err(), "nothing is left to release");
        bench.pass(Duration::from_secs(20)).await;
    }
}

/// A person releases a robot stopped for moving on its own that is out of reach by then. The
/// alarm goes with what it was refused work for, and it does its work as it is heard again.
#[tokio::test(start_paused = true)]
async fn a_robot_stopped_for_it_is_released_out_of_reach() {
    let log = Log::new();
    let robot = ours(&log);
    let (mut bench, _) = both_standing(Arc::new(robot.clone()), log).await;
    bench.may_accuse = true;
    // Along its way, where it can take its work from.
    let by = (0.1, 0.0);
    robot.strays(Some(Strays { by, heeds: true }));
    bench
        .until(FOUND_WITHIN, "it is found out", |b| {
            found_out(b, robot.id()).is_some()
        })
        .await;
    robot.strays(None);
    robot.lose_reach();
    bench.pass(Duration::from_secs(20)).await;
    assert!(found_out(&bench, robot.id()).is_some());
    let released = bench.fleet().release_breaker(robot.id()).await;
    released.expect("there is something to release");
    bench.pass(Duration::from_secs(1)).await;
    assert_eq!(found_out(&bench, robot.id()), None);
    robot.regain_reach();
    bench.submit(pinned("O-1", &robot, "X"));
    bench
        .until(PATIENCE, "it does its work", |b| b.is_completed("O-1"))
        .await;
}
