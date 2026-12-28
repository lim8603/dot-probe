//! The scenes of a robot that says it is where it is not, or is where the fleet did not
//! know it to be.

use std::sync::Arc;
use std::time::Duration;

use probe_alarm::AlarmGrade;
use probe_host_interface::HostOrder;
use serde_json::json;
use uuid::Uuid;

use super::robot::OurRobot;
use super::scenes_places::{
    FAR, before_the_crossing, crossing, kept_off_the_crossing, ours_at, ours_on_the_crossing,
};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, POSITION_IMPLAUSIBLE_CODE, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};
use crate::persist::{FleetPersistSnapshot, FleetStateRow};
use crate::place_check::NEW_PLACE_AFTER;

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// Off the crossing, farther than a robot drives between two reports.
const ELSEWHERE: (f64, f64) = (FAR.0 - 40.0, FAR.1);

/// A robot of either kind that stands on the crossing.
enum Standing {
    Ours(OurRobot),
    Vda(VdaRobot),
}

impl Standing {
    fn both(log: &Arc<Log>) -> [Self; 2] {
        let vda = VdaRobot::new(&VdaSpec::new("VDA-01", FAR), log);
        [Self::Ours(ours_on_the_crossing(log)), Self::Vda(vda)]
    }

    fn robot(&self) -> Arc<dyn BenchRobot> {
        match self {
            Self::Ours(robot) => Arc::new(robot.clone()),
            Self::Vda(robot) => Arc::new(robot.clone()),
        }
    }

    /// Has it say that it is at `place`, or where it is.
    fn says_it_is_at(&self, place: Option<(f64, f64)>) {
        match self {
            Self::Ours(robot) => robot.says_it_is_at(place),
            Self::Vda(robot) => robot.says_it_is_at(place),
        }
    }

    /// Ticks until the fleet hears that it is at `place`.
    async fn is_heard_at(&self, bench: &mut Bench, place: (f64, f64)) {
        let x = || match self {
            Self::Ours(robot) => robot.heard().map(|heard| heard.x),
            Self::Vda(robot) => robot.heard()["mobileRobotPosition"]["x"].as_f64(),
        };
        let there = |_: &Bench| x().is_some_and(|x| (x - place.0).abs() < 0.1);
        bench.until(PATIENCE, "it says where it is", there).await;
    }
}

/// `first` on the crossing and another before it, both known to the fleet and heard.
async fn both_known(first: Arc<dyn BenchRobot>, log: Arc<Log>) -> (Bench, VdaRobot) {
    let other = before_the_crossing(FAR, &log);
    let robots = vec![first, Arc::new(other.clone()) as Arc<dyn BenchRobot>];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    bench.may_accuse = true;
    for robot in bench.robots.clone() {
        bench.knows(&*robot);
    }
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    (bench, other)
}

/// The grade and variant of the alarm that `robot`'s word on its place does not add up.
pub(super) fn accused(bench: &Bench, robot: Uuid) -> Option<(AlarmGrade, String)> {
    let run = bench.run.as_ref().expect("a fleet runs");
    let robot = robot.to_string();
    let mut alarms = run.fleet.active_alarms();
    let alarm =
        alarms.find(|a| a.code.as_str() == POSITION_IMPLAUSIBLE_CODE && a.source == robot)?;
    Some((alarm.grade, alarm.params["variant"].clone()))
}

fn sent(bench: &mut Bench, order: &str, robot: &dyn BenchRobot, to: &str) {
    let serial = robot.declaration().serial_number;
    bench.submit(HostOrder::moving(order, to).pinned_to(Some(serial)));
}

/// One report puts a robot elsewhere. It has not left the crossing for that, and no other
/// is let onto it.
#[tokio::test(start_paused = true)]
async fn a_place_that_jumps_frees_nothing() {
    for which in [0, 1] {
        let log = Log::new();
        let first = &Standing::both(&log)[which];
        let id = first.robot().id();
        let (mut bench, other) = both_known(first.robot(), log).await;
        first.says_it_is_at(Some(ELSEWHERE));
        first.is_heard_at(&mut bench, ELSEWHERE).await;
        sent(&mut bench, "O-2", &other, "C");
        kept_off_the_crossing(&mut bench, &other, Duration::from_secs(1)).await;
        let told = accused(&bench, id);
        assert_eq!(told, Some((AlarmGrade::Warning, "jumped".to_owned())));
        first.says_it_is_at(None);
        kept_off_the_crossing(&mut bench, &other, Duration::from_mins(2)).await;
        assert_eq!(accused(&bench, id), None);
    }
}

/// The other way about: it may be on the crossing, as it says, and no other is let onto it
/// before that is told apart.
#[tokio::test(start_paused = true)]
async fn the_place_a_robot_jumps_to_is_kept_as_well() {
    let log = Log::new();
    let first = VdaRobot::new(&VdaSpec::new("VDA-01", ELSEWHERE), &log);
    let (mut bench, other) = both_known(Arc::new(first.clone()), log).await;
    let first = Standing::Vda(first);
    first.says_it_is_at(Some(FAR));
    first.is_heard_at(&mut bench, FAR).await;
    let run = bench.run.as_ref().expect("a fleet runs");
    let live = run.fleet.robot_snapshots();
    let live = live.iter().find(|s| s.robot_id == first.robot().id());
    assert!(live.expect("it is heard").placing.settling);
    sent(&mut bench, "O-2", &other, "C");
    kept_off_the_crossing(&mut bench, &other, Duration::from_secs(20)).await;
}

/// The fleet is started anew while the robot is out of reach, before its place was believed.
/// The runs after it keep both places too, and have no person see to it for that. Heard
/// where it was known to be, it is there, and the other is let on.
#[tokio::test(start_paused = true)]
async fn the_place_a_robot_jumped_to_is_kept_past_a_restart() {
    for which in [0, 1] {
        let log = Log::new();
        let first = if which == 0 {
            Standing::Ours(ours_at(ELSEWHERE, &log))
        } else {
            Standing::Vda(VdaRobot::new(&VdaSpec::new("VDA-01", ELSEWHERE), &log))
        };
        let robot = first.robot();
        let (mut bench, other) = both_known(Arc::clone(&robot), log).await;
        first.says_it_is_at(Some(FAR));
        first.is_heard_at(&mut bench, FAR).await;
        bench.tick().await;
        robot.lose_reach();
        for _ in 0..2 {
            bench.cut_fleet();
            bench.pass(Duration::from_secs(1)).await;
            bench.start_fleet().await;
            bench.pass(Duration::from_secs(5)).await;
        }
        sent(&mut bench, "O-2", &other, "C");
        kept_off_the_crossing(&mut bench, &other, Duration::from_mins(2)).await;
        assert_eq!(accused(&bench, robot.id()), None);
        let kept = bench.ledger.fleet_state(robot.id(), "last_place");
        let kept = kept.expect("both places are kept");
        assert!(kept.contains("460") && kept.contains("said"), "{kept}");

        first.says_it_is_at(None);
        robot.regain_reach();
        bench
            .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
            .await;
        let kept = bench.ledger.fleet_state(robot.id(), "last_place");
        assert!(kept.is_some_and(|kept| !kept.contains("said")));
    }
}

/// The robot is switched off and on again before its place was believed, the fleet running on,
/// and does not find itself: it may stand where it said. Once it says that it is where it was
/// known to be, the other is let on.
#[tokio::test(start_paused = true)]
async fn the_place_a_robot_jumped_to_is_kept_past_its_boot() {
    let log = Log::new();
    let first = ours_at(ELSEWHERE, &log);
    let (mut bench, other) = both_known(Arc::new(first.clone()), log).await;
    let standing = Standing::Ours(first.clone());
    first.says_it_is_at(Some(FAR));
    standing.is_heard_at(&mut bench, FAR).await;
    first.power_cut();
    bench.pass(Duration::from_secs(1)).await;
    first.power_on_off_the_map();
    let back = |_: &Bench| first.heard().is_some_and(|h| h.localized == Some(false));
    bench.until(PATIENCE, "it is back, lost", back).await;
    sent(&mut bench, "O-2", &other, "C");
    kept_off_the_crossing(&mut bench, &other, Duration::from_mins(2)).await;

    first.says_it_is_at(None);
    first.power_cut();
    bench.pass(Duration::from_secs(1)).await;
    first.power_on();
    bench
        .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
        .await;
}

/// Another is on its way past already when a robot says that it is on that way, at a node of
/// it or between two. The one on its way stops short of there, also where it says nothing of
/// its speed or that it stands all the way, and goes on by itself once the robot is known to
/// be elsewhere.
#[tokio::test(start_paused = true)]
async fn a_robot_on_its_way_stops_short_of_where_another_says_it_is() {
    let ahead = (FAR.0, FAR.1 + 4.0);
    let says_right = |_: &VdaRobot| {};
    let speeds = [
        says_right,
        VdaRobot::leaves_out_its_speed,
        VdaRobot::says_a_speed_of_zero,
    ];
    for (said, of_its_speed) in [FAR, ahead].iter().flat_map(|s| speeds.map(|v| (*s, v))) {
        let log = Log::new();
        let first = ours_at(ELSEWHERE, &log);
        let (mut bench, other) = both_known(Arc::new(first.clone()), log).await;
        of_its_speed(&other);
        sent(&mut bench, "O-2", &other, "C");
        let under_way = |_: &Bench| {
            let mut ahead = other.events().node_states.into_iter();
            other.standing().1 > FAR.1 - 9.5 && ahead.any(|n| n.node_id == "C" && n.released)
        };
        bench.until(PATIENCE, "it is let through", under_way).await;
        first.says_it_is_at(Some(said));
        let from = clock::now();
        while clock::since(from) < Duration::from_secs(20) {
            bench.tick().await;
            let short = said.1 - other.standing().1;
            assert!(short > 1.0, "{short} m short of it, which said {said:?}");
        }
        first.says_it_is_at(None);
        bench
            .until(PATIENCE, "it goes on", |b| b.is_completed("O-2"))
            .await;
    }
}

/// Two robots on their ways each say for a moment that they are on the way of the other.
/// Both stop for that, and neither waits for the other for good, whether they say that they
/// are paused or leave it out.
#[tokio::test(start_paused = true)]
async fn two_robots_that_say_they_are_in_each_others_way_go_on() {
    let ends = [("P0", 0.0, 0.0), ("P1", 40.0, 0.0), ("Q0", 0.0, 20.0)];
    let site = || Site {
        nodes: ends
            .into_iter()
            .chain([("Q1", 40.0, 20.0)])
            .map(|(id, x, y)| node(id, x, y))
            .collect(),
        links: [("P0", "P1"), ("Q0", "Q1")]
            .iter()
            .flat_map(|(a, b)| two_way(a, a, b))
            .collect(),
        policy: "{}",
    };
    // For a moment, and for long enough to be believed there.
    for (for_s, pause_unsaid) in [(3, false), (10, false), (3, true)] {
        let log = Log::new();
        let first = VdaRobot::new(&VdaSpec::new("VDA-01", (0.0, 0.0)), &log);
        let other = VdaRobot::new(&VdaSpec::new("VDA-02", (0.0, 20.0)), &log);
        let robots: [&VdaRobot; 2] = [&first, &other];
        if pause_unsaid {
            for robot in robots {
                robot.leaves_out_its_pause();
            }
        }
        let each = robots.map(|r| Arc::new(r.clone()) as Arc<dyn BenchRobot>);
        let mut bench = Bench::new(site(), each.to_vec(), log);
        bench.may_accuse = true;
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(70)).await;
        sent(&mut bench, "O-1", &first, "P1");
        sent(&mut bench, "O-2", &other, "Q1");
        let both_drive = |_: &Bench| robots.iter().all(|r| r.standing().0 > 3.0);
        bench
            .until(PATIENCE, "both are under way", both_drive)
            .await;
        first.says_it_is_at(Some((12.0, 20.0)));
        other.says_it_is_at(Some((12.0, 0.0)));
        bench.pass(Duration::from_secs(for_s)).await;
        if !robots.iter().all(|r| r.events().paused) {
            bench.fail("both stop for it");
        }
        first.says_it_is_at(None);
        other.says_it_is_at(None);
        bench
            .until(PATIENCE, "both orders are done", |b| {
                b.is_completed("O-1") && b.is_completed("O-2")
            })
            .await;
    }
}

/// A robot whose place jumps again and again is sent nowhere until a person has seen to it
/// and releases it, the fleet started anew by then or not, and its place stays its own.
#[tokio::test(start_paused = true)]
async fn a_robot_whose_place_keeps_jumping_waits_for_a_person() {
    for (which, restarted) in [(0, false), (1, false), (0, true), (1, true)] {
        let log = Log::new();
        let first = &Standing::both(&log)[which];
        let robot = first.robot();
        let (mut bench, other) = both_known(Arc::clone(&robot), log).await;
        for _ in 0..3 {
            first.says_it_is_at(Some(ELSEWHERE));
            first.is_heard_at(&mut bench, ELSEWHERE).await;
            first.says_it_is_at(None);
            first.is_heard_at(&mut bench, FAR).await;
        }
        if restarted {
            bench.pass(Duration::from_secs(1)).await;
            bench.cut_fleet();
            bench.pass(Duration::from_secs(2)).await;
            bench.start_fleet().await;
        }
        sent(&mut bench, "O-1", &*robot, "A");
        sent(&mut bench, "O-2", &other, "C");
        kept_off_the_crossing(&mut bench, &other, Duration::from_mins(3)).await;
        assert!((robot.standing().0 - FAR.0).abs() < 0.1, "it waits");
        let told = accused(&bench, robot.id());
        assert_eq!(told, Some((AlarmGrade::Danger, "jumped".to_owned())));

        let released = bench.fleet().release_breaker(robot.id()).await;
        released.expect("there is something to release");
        bench
            .until(PATIENCE, "both orders are done", |b| {
                b.is_completed("O-1") && b.is_completed("O-2")
            })
            .await;
        assert_eq!(accused(&bench, robot.id()), None);
    }
}

/// The ledger is reached late, and says that a person was to see to a robot that this run
/// has believed by then. It waits for that person at once, not from its next word on.
#[tokio::test(start_paused = true)]
async fn a_doubt_the_ledger_tells_of_late_waits_for_a_person_too() {
    let log = Log::new();
    let robot = ours_on_the_crossing(&log);
    let (mut bench, _) = both_known(Arc::new(robot.clone()), log).await;
    let body = json!({"variant": "jumped", "from": FAR, "to": ELSEWHERE, "times": 3});
    let row = FleetStateRow {
        robot_id: robot.id(),
        kind: "place_doubt".to_owned(),
        body,
    };
    bench.fleet().restore(FleetPersistSnapshot {
        fleet_state: vec![row],
        ..FleetPersistSnapshot::default()
    });
    sent(&mut bench, "O-1", &robot, "A");
    bench.tick().await;
    for tick in 0..150 {
        bench.tick().await;
        assert!(settling(&bench, robot.id()), "{tick}");
        let told = accused(&bench, robot.id());
        assert_eq!(told, Some((AlarmGrade::Danger, "jumped".to_owned())));
        let kept = bench.ledger.fleet_state(robot.id(), "place_doubt");
        assert!(kept.is_some(), "{tick}");
    }
    assert!((robot.standing().0 - FAR.0).abs() < 0.1, "it waits");
    let released = bench.fleet().release_breaker(robot.id()).await;
    released.expect("there is something to release");
    bench
        .until(PATIENCE, "it does its work", |b| b.is_completed("O-1"))
        .await;
    let kept = bench.ledger.fleet_state(robot.id(), "place_doubt");
    assert!(kept.is_none());
}

/// A robot is switched off and on again, the fleet running on or started anew as well.
/// Moved by people meanwhile, it is heard for a while before it is sent anywhere, and both
/// places are kept from others. Where it stood, it is sent on as soon as it has its pose.
#[tokio::test(start_paused = true)]
async fn a_robot_moved_while_it_was_off_is_heard_for_a_while_first() {
    for (moved, restarted) in [(true, false), (true, true), (false, false), (false, true)] {
        let log = Log::new();
        let robot = ours_on_the_crossing(&log);
        let (mut bench, other) = both_known(Arc::new(robot.clone()), log).await;
        robot.power_cut();
        bench.pass(Duration::from_secs(1)).await;
        if moved {
            robot.is_carried_to(ELSEWHERE);
        }
        if restarted {
            bench.cut_fleet();
            bench.pass(Duration::from_secs(1)).await;
        }
        robot.power_on();
        if restarted {
            bench.start_fleet().await;
        }
        let localized = |_: &Bench| robot.heard().is_some_and(|h| h.localized == Some(true));
        bench.until(PATIENCE, "it has its pose", localized).await;
        let from = clock::now();
        sent(&mut bench, "O-1", &robot, "A");
        if moved {
            sent(&mut bench, "O-2", &other, "C");
            kept_off_the_crossing(&mut bench, &other, Duration::from_secs(30)).await;
            let told = accused(&bench, robot.id());
            assert_eq!(told, Some((AlarmGrade::Warning, "moved".to_owned())));
        }
        bench
            .until(PATIENCE, "it is sent", |b| {
                !robot.says().executing_task.is_empty() || b.is_completed("O-1")
            })
            .await;
        // Its pose took it some seconds from when it was first heard.
        let waited = clock::since(from) + Duration::from_secs(15);
        assert_eq!(
            waited >= NEW_PLACE_AFTER,
            moved,
            "{waited:?}, restarted: {restarted}"
        );
        bench
            .until(PATIENCE, "its order is done", |b| b.is_completed("O-1"))
            .await;
        assert_eq!(accused(&bench, robot.id()), None);
    }
}

/// How long a robot is heard before it is believed elsewhere is a setting, and one that
/// waits goes by it as it is then: longer it waits on, shorter it is believed sooner.
#[tokio::test(start_paused = true)]
async fn a_robot_that_waits_goes_by_the_wait_as_it_is_changed() {
    let log = Log::new();
    let robot = ours_on_the_crossing(&log);
    let (mut bench, _) = both_known(Arc::new(robot.clone()), log).await;
    robot.power_cut();
    bench.pass(Duration::from_secs(1)).await;
    robot.is_carried_to(ELSEWHERE);
    robot.power_on();
    let localized = |_: &Bench| robot.heard().is_some_and(|h| h.localized == Some(true));
    bench.until(PATIENCE, "it has its pose", localized).await;
    let comms = bench.fleet().comms();
    comms.apply_new_place_wait_secs(300).expect("in range");
    bench.pass(NEW_PLACE_AFTER * 2).await;
    assert!(settling(&bench, robot.id()), "past the wait it began with");
    comms.apply_new_place_wait_secs(30).expect("in range");
    bench.pass(Duration::from_secs(10)).await;
    assert!(!settling(&bench, robot.id()), "believed once it holds");
}

/// The last the fleet heard of `robot`: whether it is heard on before its place is believed.
pub(super) fn settling(bench: &Bench, robot: Uuid) -> bool {
    let run = bench.run.as_ref().expect("a fleet runs");
    let live = run.fleet.robot_snapshots();
    let live = live.iter().find(|s| s.robot_id == robot);
    live.expect("it is known").placing.settling
}

/// A robot whose protocol does not tell a boot was not heard for two minutes, switched off
/// for all the fleet knows, and says as it connects that it is in another aisle. That is
/// heard for as long as from one that says it booted, and both places are kept from others.
/// Where it stood, it is believed at once.
#[tokio::test(start_paused = true)]
async fn a_vda_robot_that_connects_elsewhere_is_heard_for_a_while_first() {
    for moved in [true, false] {
        let log = Log::new();
        let robot = VdaRobot::new(&VdaSpec::new("VDA-01", FAR), &log);
        let (mut bench, other) = both_known(Arc::new(robot.clone()), log).await;
        robot.lose_reach();
        bench.pass(Duration::from_mins(2)).await;
        robot.says_it_is_at(moved.then_some(ELSEWHERE));
        robot.regain_reach();
        bench.pass(Duration::from_secs(1)).await;
        sent(&mut bench, "O-2", &other, "C");
        kept_off_the_crossing(&mut bench, &other, Duration::from_secs(50)).await;
        assert_eq!(settling(&bench, robot.id()), moved);
        let told = accused(&bench, robot.id());
        let moved = moved.then(|| (AlarmGrade::Warning, "moved".to_owned()));
        assert_eq!(told, moved);
        robot.says_it_is_at(None);
        sent(&mut bench, "O-1", &robot, "A");
        bench
            .until(PATIENCE, "both orders are done", |b| {
                b.is_completed("O-1") && b.is_completed("O-2")
            })
            .await;
        assert_eq!(accused(&bench, robot.id()), None);
    }
}

/// A robot drives through a dead spot, and is heard again further on its way or at the end
/// of it. The fleet let it drive there: nothing is in doubt, and it is not held for that.
#[tokio::test(start_paused = true)]
async fn a_robot_heard_again_on_its_way_is_believed_at_once() {
    for unheard in [12, 60].map(Duration::from_secs) {
        for ours in [true, false] {
            let log = Log::new();
            let robot: Arc<dyn BenchRobot> = if ours {
                Arc::new(ours_at(ELSEWHERE, &log))
            } else {
                Arc::new(VdaRobot::new(&VdaSpec::new("VDA-01", ELSEWHERE), &log))
            };
            let (mut bench, _) = both_known(Arc::clone(&robot), log).await;
            sent(&mut bench, "O-1", &*robot, "X");
            let under_way = |_: &Bench| robot.standing().0 > ELSEWHERE.0 + 0.5;
            bench.until(PATIENCE, "it is under way", under_way).await;
            robot.lose_reach();
            bench.pass(unheard).await;
            robot.regain_reach();
            for _ in 0..15 {
                bench.tick().await;
                let case = format!("ours: {ours}, after {unheard:?}");
                assert!(!settling(&bench, robot.id()), "{case}");
                assert_eq!(accused(&bench, robot.id()), None, "{case}");
            }
            bench
                .until(PATIENCE, "it is done", |b| b.is_completed("O-1"))
                .await;
        }
    }
}

/// The fleet is started anew while a robot is on its way. Where the robot says it is on that
/// way it is believed at once and goes on; elsewhere it is in doubt, whatever it says of its
/// work, and once it is back it does that work.
#[tokio::test(start_paused = true)]
async fn a_robot_at_work_is_measured_by_its_way_after_a_restart() {
    for ours in [true, false] {
        for misplaced in [false, true] {
            let case = format!("ours: {ours}, misplaced: {misplaced}");
            let log = Log::new();
            let first = if ours {
                Standing::Ours(ours_at(ELSEWHERE, &log))
            } else {
                Standing::Vda(VdaRobot::new(&VdaSpec::new("VDA-01", ELSEWHERE), &log))
            };
            let robot = first.robot();
            let (mut bench, _) = both_known(Arc::clone(&robot), log).await;
            sent(&mut bench, "O-1", &*robot, "X");
            let under_way = |_: &Bench| robot.standing().0 > ELSEWHERE.0 + 5.0;
            bench.until(PATIENCE, "it is under way", under_way).await;
            bench.cut_fleet();
            bench.pass(Duration::from_secs(1)).await;
            first.says_it_is_at(misplaced.then_some((ELSEWHERE.0, ELSEWHERE.1 - 30.0)));
            bench.start_fleet().await;
            for _ in 0..25 {
                bench.tick().await;
                if !misplaced {
                    assert!(!settling(&bench, robot.id()), "{case}");
                }
            }
            assert_eq!(settling(&bench, robot.id()), misplaced, "{case}");
            let told = accused(&bench, robot.id());
            let moved = misplaced.then(|| (AlarmGrade::Warning, "moved".to_owned()));
            assert_eq!(told, moved, "{case}");
            first.says_it_is_at(None);
            bench
                .until(PATIENCE, "it is done", |b| b.is_completed("O-1"))
                .await;
            assert_eq!(accused(&bench, robot.id()), None, "{case}");
        }
    }
}

/// A robot drives on out of reach to the end of what it was let, and is started again there.
/// It comes back without its work, and does not find its pose. It stands somewhere on that
/// way, and nobody else is let onto it, the fleet started anew by then or not.
#[tokio::test(start_paused = true)]
async fn a_robot_that_comes_back_lost_keeps_the_way_it_was_let_drive() {
    for restarted in [false, true] {
        let log = Log::new();
        let robot = ours_at(ELSEWHERE, &log);
        let (mut bench, other) = both_known(Arc::new(robot.clone()), log).await;
        bench.may_give_up = true;
        sent(&mut bench, "O-1", &robot, "X");
        let under_way = |_: &Bench| robot.standing().0 > ELSEWHERE.0 + 0.5;
        bench.until(PATIENCE, "it is under way", under_way).await;
        robot.lose_reach();
        let there = |_: &Bench| (robot.standing().0 - FAR.0).abs() < 0.3;
        bench.until(PATIENCE, "it drives on", there).await;
        robot.power_cut();
        bench.pass(Duration::from_secs(1)).await;
        robot.regain_reach();
        robot.power_on_off_the_map();
        let back = |_: &Bench| robot.heard().is_some_and(|h| h.executing_task.is_empty());
        bench.until(PATIENCE, "it is back", back).await;
        bench.pass(Duration::from_secs(5)).await;
        if restarted {
            bench.cut_fleet();
            bench.pass(Duration::from_secs(1)).await;
            bench.start_fleet().await;
            bench.pass(Duration::from_secs(5)).await;
        }
        sent(&mut bench, "O-2", &other, "C");
        kept_off_the_crossing(&mut bench, &other, Duration::from_mins(2)).await;
    }
}

/// The robots are on the broker before what the ledger holds is read back, as with a ledger
/// reached late. One that waits for its place to be believed is measured by what the ledger
/// says of it then, and one believed by then is not doubted for it.
#[tokio::test(start_paused = true)]
async fn what_the_ledger_knows_late_counts_for_a_robot_that_waits() {
    for (late, known, waits, doubted) in [
        (5, None, true, false),
        (5, Some(FAR), false, false),
        (5, Some(ELSEWHERE), true, true),
        (90, Some(ELSEWHERE), false, false),
    ] {
        let log = Log::new();
        let robot = ours_on_the_crossing(&log);
        let other = before_the_crossing(FAR, &log);
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(robot.clone()), Arc::new(other)];
        let mut bench = Bench::new(crossing(FAR), robots, log);
        bench.may_accuse = true;
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(late)).await;
        let row = known.map(|(x, y)| FleetStateRow {
            robot_id: robot.id(),
            kind: "last_place".to_owned(),
            body: serde_json::json!({"x": x, "y": y}),
        });
        bench.fleet().restore(FleetPersistSnapshot {
            fleet_state: row.into_iter().collect(),
            ..FleetPersistSnapshot::default()
        });
        let case = format!("after {late} s, known at {known:?}");
        for tick in 0..15 {
            bench.tick().await;
            let accused = accused(&bench, robot.id()).is_some();
            // It takes the robot's next report.
            if tick >= 10 || !doubted {
                assert_eq!(accused, doubted, "{case}");
            }
            if doubted {
                let kept = bench.ledger.fleet_state(robot.id(), "last_place");
                let kept = kept.expect("its place is kept");
                assert!(kept.contains("460"), "not at its word: {kept}");
            }
        }
        let live = bench.fleet().robot_snapshots();
        let live = live.iter().find(|s| s.robot_id == robot.id());
        let live = live.expect("it is heard");
        assert_eq!(live.placing.settling, waits, "{case}");
    }
}

/// Nothing the fleet knew speaks for where a new robot says it is, and the fleet is started
/// anew before it is believed. What the robot said to the run before is no more than its word:
/// it is heard for as long again.
#[tokio::test(start_paused = true)]
async fn a_new_robot_is_not_believed_for_what_it_said_before_a_restart() {
    let log = Log::new();
    let robot = ours_on_the_crossing(&log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(robot.clone())];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    bench.may_accuse = true;
    robot.says_it_is_at(Some(ELSEWHERE));
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(20)).await;
    for run in 0..2 {
        assert!(settling(&bench, robot.id()), "run {run}");
        bench.cut_fleet();
        bench.pass(Duration::from_secs(1)).await;
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(20)).await;
    }
    for second in 20..50 {
        assert!(settling(&bench, robot.id()), "{second}");
        bench.pass(Duration::from_secs(1)).await;
    }
    bench.pass(Duration::from_secs(20)).await;
    assert!(!settling(&bench, robot.id()), "it held for a minute");
}

/// A person releases a robot whose word is not believed while it is out of reach, the fleet
/// started anew by then or not. The alarm goes at once and stays gone, through another start
/// too, and the robot does its work as it is heard again.
#[tokio::test(start_paused = true)]
async fn a_robot_released_out_of_reach_is_not_doubted_again() {
    for (which, restarted) in [(0, false), (1, false), (0, true), (1, true)] {
        let case = format!("{which}, started anew: {restarted}");
        let log = Log::new();
        let first = &Standing::both(&log)[which];
        let robot = first.robot();
        let (mut bench, _) = both_known(Arc::clone(&robot), log).await;
        for _ in 0..3 {
            first.says_it_is_at(Some(ELSEWHERE));
            first.is_heard_at(&mut bench, ELSEWHERE).await;
            first.says_it_is_at(None);
            first.is_heard_at(&mut bench, FAR).await;
        }
        robot.lose_reach();
        if restarted {
            bench.pass(Duration::from_secs(1)).await;
            bench.cut_fleet();
            bench.pass(Duration::from_secs(1)).await;
            bench.start_fleet().await;
        }
        bench.pass(Duration::from_secs(20)).await;
        let danger = Some((AlarmGrade::Danger, "jumped".to_owned()));
        assert_eq!(accused(&bench, robot.id()), danger, "{case}");

        let released = bench.fleet().release_breaker(robot.id()).await;
        released.expect("there is something to release");
        bench.pass(Duration::from_secs(1)).await;
        for _ in 0..10 {
            bench.tick().await;
            assert_eq!(accused(&bench, robot.id()), None, "{case}");
            let kept = bench.ledger.fleet_state(robot.id(), "place_doubt");
            assert_eq!(kept, None, "{case}");
        }
        let again = bench.fleet().release_breaker(robot.id()).await;
        again.expect_err("nothing holds it any more");
        bench.cut_fleet();
        bench.pass(Duration::from_secs(1)).await;
        bench.start_fleet().await;
        robot.regain_reach();
        sent(&mut bench, "O-1", &*robot, "A");
        bench
            .until(PATIENCE, "it does its work", |b| b.is_completed("O-1"))
            .await;
        assert_eq!(accused(&bench, robot.id()), None, "{case}");
    }
}
