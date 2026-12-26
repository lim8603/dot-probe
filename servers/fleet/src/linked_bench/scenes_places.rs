//! The scenes of where the fleet takes a robot to stand: where it last said it stood,
//! localized, and nowhere while it never did.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::scenes_unanswered::is_named_unheard;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, PAST_THE_WINDOW, SOLUTION, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);

/// Where the crossing lies in the scenes with a robot on it: far from the origin.
pub(super) const FAR: (f64, f64) = (500.0, 500.0);

/// A way from `B` over `X` to `C`, and one from `A` that ends at `X`, both driven both
/// ways, with `X` at `x`. No robot is moved out of the way.
pub(super) fn crossing(x: (f64, f64)) -> Site {
    Site {
        nodes: [("A", -40.0, 0.0), ("X", 0.0, 0.0), ("B", 0.0, -10.0)]
            .into_iter()
            .chain([("C", 0.0, 10.0)])
            .map(|(id, east, north)| node(id, x.0 + east, x.1 + north))
            .collect(),
        links: [("A", "X"), ("B", "X"), ("X", "C")]
            .iter()
            .flat_map(|(a, b)| two_way(&format!("{a}{b}"), a, b))
            .collect(),
        policy: r#"{"traffic":{"give_way_to":"wait_node"}}"#,
    }
}

/// The robot at `B` of the [`crossing`] at `x`, to be sent over it.
pub(super) fn before_the_crossing(x: (f64, f64), log: &Arc<Log>) -> VdaRobot {
    VdaRobot::new(&VdaSpec::new("VDA-02", (x.0, x.1 - 10.0)), log)
}

fn sent_over_the_crossing(bench: &mut Bench) {
    bench.submit(HostOrder::moving("O-2", "C").pinned_to(Some("VDA-02".to_owned())));
}

/// Lets `time` pass, in which `other` may not be let onto the crossing.
pub(super) async fn kept_off_the_crossing(bench: &mut Bench, other: &VdaRobot, time: Duration) {
    let from = clock::now();
    while clock::since(from) < time {
        bench.tick().await;
        let mut ahead = other.events().node_states.into_iter();
        if ahead.any(|node| node.node_id == "X" && node.released) {
            bench.fail("a robot is let onto the node another stands at");
        }
    }
}

/// A bench with `standing` on the crossing and the second robot before it, both heard.
async fn one_on_the_crossing(standing: Arc<dyn BenchRobot>, log: Arc<Log>) -> (Bench, VdaRobot) {
    let other = before_the_crossing(FAR, &log);
    let robots = vec![standing, Arc::new(other.clone()) as Arc<dyn BenchRobot>];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    (bench, other)
}

pub(super) fn ours_on_the_crossing(log: &Arc<Log>) -> OurRobot {
    ours_at(FAR, log)
}

pub(super) fn ours_at(at: (f64, f64), log: &Arc<Log>) -> OurRobot {
    let spec = OurSpec {
        id: Uuid::new_v4(),
        serial: "OUR-01",
        at,
        lag: Duration::from_millis(100),
        dials: Dials::BeforeThePort,
    };
    OurRobot::new(&spec, log)
}

/// Whether the last the fleet heard of `robot` says it is localized.
fn heard_localized(robot: &OurRobot) -> bool {
    let heard = robot.heard().expect("it was heard");
    heard.localized == Some(true)
}

/// Where people put a robot they take off the floor.
const OFF_THE_FLOOR: (f64, f64) = (FAR.0 - 60.0, FAR.1 - 60.0);

/// People take `bench`'s robots off the roster but for `left`.
fn only_on_the_roster(bench: &mut Bench, left: &dyn BenchRobot) {
    let roster = vec![left.declaration()];
    bench.fleet().apply_robot_roster(SOLUTION, roster, None);
}

/// People switch a robot off, carry it away and take it off the roster, in either order, the
/// fleet started anew between the two or not. Its place is free once it is both off the
/// roster and not heard, and is its own again as it is put back and heard after all.
#[tokio::test(start_paused = true)]
async fn a_robot_taken_off_the_roster_keeps_its_place_until_it_is_not_heard() {
    for (off_first, restarted) in [(false, false), (false, true), (true, false)] {
        let log = Log::new();
        let robot = ours_on_the_crossing(&log);
        let (mut bench, other) = one_on_the_crossing(Arc::new(robot.clone()), log).await;
        let taken_away = || {
            robot.power_cut();
            robot.is_carried_to(OFF_THE_FLOOR);
        };
        if off_first {
            taken_away();
            bench.pass(Duration::from_secs(20)).await;
        } else {
            only_on_the_roster(&mut bench, &other);
        }
        sent_over_the_crossing(&mut bench);
        kept_off_the_crossing(&mut bench, &other, Duration::from_mins(1)).await;
        if restarted {
            taken_away();
            bench.cut_fleet();
            bench.pass(GONE).await;
            bench.start_fleet().await;
            kept_off_the_crossing(&mut bench, &other, PAST_THE_WINDOW).await;
            let run = bench.run.as_ref().expect("a fleet runs");
            let stuck = |a: &probe_alarm::Alarm| a.params.get("stuck").cloned();
            let told = run.fleet.active_alarms().find_map(stuck);
            assert_eq!(
                told.as_deref(),
                Some("OUR-01 (silent)"),
                "who is in the way"
            );
        }
        if off_first || restarted {
            only_on_the_roster(&mut bench, &other);
        } else {
            taken_away();
        }
        bench
            .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
            .await;
        assert!(!is_named_unheard(&bench, robot.id()), "nobody looks for it");

        robot.is_carried_to(FAR);
        robot.power_on();
        bench.pass(Duration::from_secs(2)).await;
        let localized = |_: &Bench| heard_localized(&robot);
        bench.until(PATIENCE, "it is heard again", localized).await;
        bench.submit(HostOrder::moving("O-3", "B").pinned_to(Some("VDA-02".to_owned())));
        kept_off_the_crossing(&mut bench, &other, Duration::from_mins(1)).await;
    }
}

/// A robot breaks down on its way over the crossing with an order, and people take it away and
/// off the roster. It keeps the floor as long as its order is not cancelled: neither its place
/// nor its way keeps the others out from then on.
#[tokio::test(start_paused = true)]
async fn a_robot_broken_down_at_its_work_frees_the_floor_once_it_is_taken_off() {
    let log = Log::new();
    let robot = ours_at((FAR.0 - 40.0, FAR.1), &log);
    let (mut bench, other) = one_on_the_crossing(Arc::new(robot.clone()), log).await;
    bench.may_give_up = true;
    bench.submit(HostOrder::moving("O-1", "X").pinned_to(Some("OUR-01".to_owned())));
    let there = |_: &Bench| robot.standing().0 > FAR.0 - 0.6;
    bench.until(PATIENCE, "it is about there", there).await;
    robot.power_cut();
    robot.is_carried_to(OFF_THE_FLOOR);
    sent_over_the_crossing(&mut bench);
    kept_off_the_crossing(&mut bench, &other, Duration::from_mins(1)).await;
    only_on_the_roster(&mut bench, &other);
    kept_off_the_crossing(&mut bench, &other, Duration::from_mins(1)).await;
    assert!(is_named_unheard(&bench, robot.id()), "its order waits");
    bench.withdraw("O-1");
    bench
        .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
        .await;
    assert!(!is_named_unheard(&bench, robot.id()));
}

/// A robot of the roster that was never heard stands nowhere the fleet knows: it keeps
/// nothing from the others, least of all the origin of the map, where a node lies or a
/// link passes.
#[tokio::test(start_paused = true)]
async fn a_robot_never_heard_stands_in_nobodys_way() {
    for x in [(0.0, 0.0), (30.0, 0.0), FAR] {
        for restarted in [false, true] {
            let log = Log::new();
            let first = VdaRobot::new(&VdaSpec::new("VDA-01", (x.0 - 40.0, x.1)), &log);
            let other = before_the_crossing(x, &log);
            let robots: Vec<Arc<dyn BenchRobot>> =
                vec![Arc::new(first.clone()), Arc::new(other.clone())];
            let mut bench = Bench::new(crossing(x), robots, log);
            bench.knows(&other);
            first.lose_reach();
            if restarted {
                bench.start_fleet().await;
                bench.pass(Duration::from_secs(3)).await;
                bench.cut_fleet();
            }
            bench.start_fleet().await;
            sent_over_the_crossing(&mut bench);
            bench
                .until(Duration::from_secs(30), "the order is done", |b| {
                    b.is_completed("O-2")
                })
                .await;
        }
    }
}

/// A robot on the crossing goes on saying what it does and no longer where it is. It
/// stands where it last said it did, and no other is let onto it there.
#[tokio::test(start_paused = true)]
async fn a_robot_that_no_longer_says_where_it_is_keeps_its_place() {
    let log = Log::new();
    let first = VdaRobot::new(&VdaSpec::new("VDA-01", FAR), &log);
    let (mut bench, other) = one_on_the_crossing(Arc::new(first.clone()), log).await;
    assert!(!first.heard()["mobileRobotPosition"].is_null());
    first.lose_position();
    bench
        .until(PATIENCE, "it is heard without its position", |_| {
            first.heard()["mobileRobotPosition"].is_null()
        })
        .await;
    sent_over_the_crossing(&mut bench);
    kept_off_the_crossing(&mut bench, &other, PAST_THE_WINDOW).await;
}

/// One of our robots is switched off and on where it stands on the crossing. Until it has
/// found its first pose it says the origin, and that it is not localized: it stands where
/// it did.
#[tokio::test(start_paused = true)]
async fn a_robot_started_again_where_it_stands_keeps_its_place() {
    let log = Log::new();
    let first = ours_on_the_crossing(&log);
    let (mut bench, other) = one_on_the_crossing(Arc::new(first.clone()), log).await;
    assert!(heard_localized(&first));
    first.power_cut();
    bench.pass(Duration::from_secs(1)).await;
    first.power_on();
    sent_over_the_crossing(&mut bench);
    kept_off_the_crossing(&mut bench, &other, Duration::from_secs(5)).await;
    assert!(!heard_localized(&first), "it is still looking for its pose");
    kept_off_the_crossing(&mut bench, &other, Duration::from_secs(30)).await;
    assert!(heard_localized(&first));
}

/// The fleet is started again while a robot with nothing to do stands on the crossing and
/// is not heard. The next run keeps its place until it is, however long that takes, and so
/// does the run after it.
#[tokio::test(start_paused = true)]
async fn a_restarted_fleet_keeps_the_place_of_a_robot_it_does_not_hear() {
    let log = Log::new();
    let first = VdaRobot::new(&VdaSpec::new("VDA-01", FAR), &log);
    let (mut bench, other) = one_on_the_crossing(Arc::new(first.clone()), log).await;
    assert!(!first.heard().is_null());
    first.lose_reach();
    for _ in 0..2 {
        bench.cut_fleet();
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench.pass(PAST_THE_WINDOW).await;
    }
    sent_over_the_crossing(&mut bench);
    kept_off_the_crossing(&mut bench, &other, PAST_THE_WINDOW).await;
    let standing = first.id().to_string();
    let run = bench.run.as_ref().expect("a fleet runs");
    let mut alarms = run.fleet.active_alarms();
    let named = alarms.find(|a| a.source == standing);
    assert!(named.is_none(), "a robot left switched off: {named:?}");
}

/// The same with one of our robots, whose power was off meanwhile: heard again before it
/// has found its pose, it still stands where it did.
#[tokio::test(start_paused = true)]
async fn a_restarted_fleet_keeps_the_place_of_a_robot_that_starts_up() {
    let log = Log::new();
    let first = ours_on_the_crossing(&log);
    let (mut bench, other) = one_on_the_crossing(Arc::new(first.clone()), log).await;
    assert!(heard_localized(&first));
    bench.cut_fleet();
    first.power_cut();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    sent_over_the_crossing(&mut bench);
    kept_off_the_crossing(&mut bench, &other, Duration::from_secs(5)).await;
    first.power_on();
    kept_off_the_crossing(&mut bench, &other, Duration::from_secs(5)).await;
    assert!(!heard_localized(&first), "it is still looking for its pose");
    kept_off_the_crossing(&mut bench, &other, Duration::from_secs(30)).await;
    assert!(heard_localized(&first));
}

/// The first robot is out of reach from before the restart and the window for it has
/// passed. No other is let onto the crossing it stands on, or drove onto unheard, by its
/// place or by its way.
async fn restarted_past_the_window(bench: &mut Bench, other: &VdaRobot, to: &str) {
    // The work of the robot that does not come back is given up, or held.
    bench.may_give_up = true;
    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench.pass(PAST_THE_WINDOW).await;
    let first = bench.robots[0].id();
    for kind in ["unheard_way", "last_place"] {
        assert!(bench.ledger.fleet_state(first, kind).is_some(), "{kind}");
    }
    bench.submit(HostOrder::moving("O-2", to).pinned_to(Some("VDA-02".to_owned())));
    kept_off_the_crossing(bench, other, PAST_THE_WINDOW).await;
}

/// A robot held on the crossing with the rest of its way ahead is not heard again after a
/// restart. Its way and its place are kept past the window. While it stands its place is
/// not written anew.
#[tokio::test(start_paused = true)]
async fn a_robot_standing_on_its_way_keeps_its_place_past_the_window() {
    let log = Log::new();
    let first = VdaRobot::new(&VdaSpec::new("VDA-01", (FAR.0 - 40.0, FAR.1)), &log);
    let other = before_the_crossing(FAR, &log);
    // Where the first drives to. Not localized, it is moved nowhere.
    let ahead = VdaRobot::new(&VdaSpec::new("VDA-03", (FAR.0, FAR.1 + 10.0)), &log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![
        Arc::new(first.clone()),
        Arc::new(other.clone()),
        Arc::new(ahead.clone()),
    ];
    let mut site = crossing(FAR);
    // Driven both ways, the link on would be held from its other end, and the crossing
    // with it.
    site.links.retain(|link| link.from != "C");
    let mut bench = Bench::new(site, robots, log);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    ahead.lose_position();
    bench.pass(Duration::from_secs(2)).await;
    bench.submit(HostOrder::moving("O-1", "C").pinned_to(Some("VDA-01".to_owned())));
    let place = |b: &Bench| {
        let row = b.ledger.fleet_state(first.id(), "last_place");
        row.map(str::to_owned)
    };
    bench
        .until(PATIENCE, "it is under way", |_| {
            first.standing().0 > FAR.0 - 20.0
        })
        .await;
    assert_eq!(place(&bench), None, "its way is kept while it drives");
    bench
        .until(PATIENCE, "it stands on the crossing", |_| {
            !first.events().driving && (first.standing().0 - FAR.0).abs() < 0.3
        })
        .await;
    bench.pass(Duration::from_secs(1)).await;
    let stands = place(&bench);
    assert!(stands.is_some(), "its place is kept");
    for _ in 0..25 {
        bench.tick().await;
        assert_eq!(place(&bench), stands);
    }
    first.lose_reach();
    restarted_past_the_window(&mut bench, &other, "A").await;
}

/// A robot drives onto the crossing out of reach. It is known to stand short of it, on the
/// link that leads there, and is not heard again after a restart.
#[tokio::test(start_paused = true)]
async fn a_robot_gone_silent_on_its_way_keeps_its_place_past_the_window() {
    let log = Log::new();
    let first = VdaRobot::new(&VdaSpec::new("VDA-01", (FAR.0 - 40.0, FAR.1)), &log);
    let other = before_the_crossing(FAR, &log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(first.clone()), Arc::new(other.clone())];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    bench.submit(HostOrder::moving("O-1", "X").pinned_to(Some("VDA-01".to_owned())));
    bench
        .until(PATIENCE, "it is under way", |_| {
            first.standing().0 > FAR.0 - 20.0
        })
        .await;
    first.lose_reach();
    bench.pass(Duration::from_secs(15)).await;
    assert!((first.standing().0 - FAR.0).abs() < 0.3, "it drove on");
    restarted_past_the_window(&mut bench, &other, "C").await;
}

/// How soon a robot that does not find its pose is named: the drive-stall limit and what
/// the messages take.
const NAMED_WITHIN: Duration = Duration::from_secs(35);

/// Lets the time an order may stand still in pass, and more. An alarm about the robot,
/// which says that it does not know where it is, stands soon and to the end.
async fn is_named_for_its_pose(bench: &mut Bench, robot: Uuid) {
    let named = |b: &Bench| {
        let run = b.run.as_ref().expect("a fleet runs");
        let mut alarms = run.fleet.active_alarms();
        alarms.any(|a| a.source == robot.to_string() && a.message.contains("not localized"))
    };
    bench.until(NAMED_WITHIN, "it is named", named).await;
    bench.pass(Duration::from_secs(100)).await;
    assert!(named(bench));
}

/// Work bound to a robot that lost its pose waits, and an alarm says for what: before the
/// robot set off, and between the two drives of a payload. The robot reports no error.
#[tokio::test(start_paused = true)]
async fn work_that_waits_for_a_vda_robot_to_be_localized_is_not_silent() {
    for under_way in [false, true] {
        let log = Log::new();
        let robot = before_the_crossing(FAR, &log);
        let still = VdaRobot::new(&VdaSpec::new("VDA-01", (FAR.0 - 40.0, FAR.1)), &log);
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(robot.clone()), Arc::new(still)];
        let mut bench = Bench::new(crossing(FAR), robots, log);
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        if under_way {
            let order = HostOrder::new("T-1", "X", "C", "box");
            bench.submit(order.pinned_to(Some("VDA-02".to_owned())));
            let drives = |_: &Bench| robot.events().driving;
            bench
                .until(PATIENCE, "it drives to the payload", drives)
                .await;
        }
        robot.lose_position();
        bench.pass(Duration::from_secs(2)).await;
        if !under_way {
            sent_over_the_crossing(&mut bench);
        }
        is_named_for_its_pose(&mut bench, robot.id()).await;
        assert!(!robot.events().driving);
    }
}

/// The same for one of our robots that starts up and does not find its pose.
#[tokio::test(start_paused = true)]
async fn work_that_waits_for_one_of_ours_to_be_localized_is_not_silent() {
    let log = Log::new();
    let robot = ours_on_the_crossing(&log);
    let other = before_the_crossing(FAR, &log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(robot.clone()), Arc::new(other)];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    robot.power_cut();
    bench.pass(Duration::from_secs(1)).await;
    robot.power_on_off_the_map();
    bench.pass(Duration::from_secs(1)).await;
    bench.submit(HostOrder::moving("O-1", "A").pinned_to(Some("OUR-01".to_owned())));
    is_named_for_its_pose(&mut bench, robot.id()).await;
}
