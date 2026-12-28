//! The scenes of what a VDA 5050 robot says of itself, or leaves the fleet to know: how
//! seldom it reports, which map it stands on, how fast it may drive from where it stands, and
//! that a person has it.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostStepKind};

use super::scenes::crossing;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, SOLUTION, TICK};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);

fn alarms(bench: &Bench) -> Vec<String> {
    let run = bench.run.as_ref().expect("a fleet runs");
    let alarms = run.fleet.active_alarms();
    alarms.map(|a| a.code.as_str().to_owned()).collect()
}

/// Ticks until `done` and returns the fastest `robot` went meanwhile, m/s.
async fn fastest_until(
    bench: &mut Bench,
    robot: &VdaRobot,
    done: impl Fn(&Bench, u32) -> bool,
) -> f64 {
    let (mut was, mut top, mut ticks) = (robot.standing(), 0.0_f64, 0);
    while !done(bench, ticks) {
        assert!(ticks < 3_000, "it takes too long");
        bench.tick().await;
        ticks += 1;
        let at = robot.standing();
        let gone = (at.0 - was.0).hypot(at.1 - was.1);
        top = top.max(gone / TICK.as_secs_f64());
        was = at;
    }
    top
}

/// A robot called off partway along a link sets off from there with its next order, and
/// keeps to the link's limit on what is left of it.
#[tokio::test(start_paused = true)]
async fn a_robot_that_sets_off_partway_keeps_to_the_links_limit() {
    let log = Log::new();
    let mut site = crossing();
    for link in &mut site.links {
        link.speed_limit = Some(0.5);
    }
    let robot = VdaRobot::new(&VdaSpec::new("VDA-01", (-20.0, 0.0)), &log);
    let mut bench = Bench::new(site, vec![Arc::new(robot.clone())], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "M", "K", "pallet"));
    bench
        .until(PATIENCE, "on its way", |_| robot.standing().0 > -15.0)
        .await;
    let before = fastest_until(&mut bench, &robot, |_, ticks| ticks == 50).await;
    assert!(before > 0.4 && before < 0.6, "{before:.2} m/s");
    bench.withdraw("T-1");
    bench
        .until(PATIENCE, "it stands", |b| {
            b.state_of("T-1").is_some_and(HostOrderState::is_final) && !robot.events().driving
        })
        .await;
    assert!(robot.standing().0 < 0.0, "between the nodes");
    bench.submit(HostOrder::moving("T-2", "K"));
    let top = fastest_until(&mut bench, &robot, |b, _| b.is_completed("T-2")).await;
    assert!(top < 0.6, "drove at {top:.2} m/s where 0.5 is allowed");
}

/// A robot that leaves long between two reports, and well under what the fleet takes one for
/// lost after, goes on with its work once it is heard again after one that got lost.
#[tokio::test(start_paused = true)]
async fn a_robot_that_reports_seldom_goes_on_after_a_lost_report() {
    // Whichever of its reports it is: as it drives there, picks, drives on or drops.
    for nth in 1..=6 {
        let log = Log::new();
        let spec = VdaSpec {
            more: "minimum_state_interval_s = 6.0\nstate_interval_s = 6.0",
            ..VdaSpec::new("VDA-01", (-20.0, 0.0))
        };
        let robot = VdaRobot::new(&spec, &log);
        let mut bench = Bench::new(crossing(), vec![Arc::new(robot.clone())], log);
        bench.start_fleet().await;
        let steps = vec![
            HostOrderStep::new(HostStepKind::Pick, "M"),
            HostOrderStep::new(HostStepKind::Drop, "K"),
        ];
        bench.submit(HostOrder::new("T-1", "M", "K", "pallet").with_steps(steps));
        bench
            .until(PATIENCE, "it drives", |_| robot.standing().0 > -19.0)
            .await;
        for _ in 0..nth {
            let was = robot.heard()["headerId"].clone();
            while robot.heard()["headerId"] == was {
                bench.tick().await;
            }
        }
        robot.is_muted(true);
        bench.pass(Duration::from_millis(11_700)).await;
        robot.is_muted(false);
        let what = format!("its work is done, lost after report {nth}");
        bench
            .until(PATIENCE, &what, |b| b.is_completed("T-1"))
            .await;
        bench.pass(Duration::from_secs(20)).await;
        assert_eq!(alarms(&bench), [""; 0], "{nth}");
    }
}

/// Whom the alarm of a robot that waits names as in its way.
fn in_the_way(bench: &Bench) -> Option<String> {
    let run = bench.run.as_ref().expect("a fleet runs");
    let mut alarms = run.fleet.active_alarms();
    alarms.find_map(|a| a.params.get("stuck").cloned())
}

/// Whether the fleet believes `robot` where it says it is.
fn is_believed(bench: &Bench, robot: &VdaRobot) -> bool {
    let run = bench.run.as_ref().expect("a fleet runs");
    let mut heard = run.fleet.robot_snapshots().into_iter();
    heard.any(|heard| heard.robot_id == robot.id() && heard.localized)
}

/// People take all robots off the roster but `left`.
fn only_on_the_roster(bench: &mut Bench, left: &VdaRobot) {
    let roster = vec![left.declaration()];
    bench.fleet().apply_robot_roster(SOLUTION, roster, None);
}

/// `robot` is ordered to `place`.
fn moving(order: &str, place: &str, robot: &str) -> HostOrder {
    HostOrder::moving(order, place).pinned_to(Some(robot.to_owned()))
}

/// The way of one robot over the place of another, which names its map otherwise than the
/// fleet: that one and the one that is sent.
async fn over_one_on_another_map() -> (Bench, VdaRobot, VdaRobot) {
    let log = Log::new();
    let names_another = VdaRobot::new(&VdaSpec::new("VDA-01", (10.0, 0.0)), &log);
    names_another.says_it_is_on(Some("upper"));
    let other = VdaRobot::new(&VdaSpec::new("VDA-02", (-20.0, 0.0)), &log);
    let robots = vec![
        Arc::new(names_another.clone()) as Arc<dyn BenchRobot>,
        Arc::new(other.clone()),
    ];
    let mut bench = Bench::new(crossing(), robots, log);
    bench.start_fleet().await;
    bench.submit(moving("T-1", "K", "VDA-01"));
    bench.submit(moving("T-2", "K", "VDA-02"));
    bench.pass(Duration::from_mins(2)).await;
    assert!(names_another.orders_got().is_empty(), "sent work");
    let told = alarms(&bench);
    assert!(
        told.iter().any(|code| code == "VDA5050_MAP_NOT_ENABLED"),
        "{told:?}"
    );
    assert!(other.standing().0 < 9.0, "it is kept off it");
    let why = in_the_way(&bench);
    assert_eq!(why.as_deref(), Some("VDA-01 (not_localized)"));
    (bench, names_another, other)
}

/// A robot stands on the floor and names its map otherwise than the fleet, as one that is new
/// there does. It is given no work, and no other is sent into it, before a restart of the fleet
/// or after. With its map named as the fleet's it is where it says at once, and works.
#[tokio::test(start_paused = true)]
async fn a_robot_that_names_another_map_is_not_driven_into() {
    let (mut bench, names_another, other) = over_one_on_another_map().await;
    bench.cut_fleet();
    bench.start_fleet().await;
    bench.pass(Duration::from_mins(2)).await;
    assert!(other.standing().0 < 9.0, "it is kept off it");

    names_another.says_it_is_on(None);
    bench
        .until(Duration::from_secs(6), "it is believed there", |b| {
            is_believed(b, &names_another)
        })
        .await;
    bench
        .until(PATIENCE, "both work", |b| {
            b.is_completed("T-1") || b.is_completed("T-2")
        })
        .await;
}

/// It does stand on another floor, and goes on saying so. Once people take it off the roster
/// its place there is nobody's here.
#[tokio::test(start_paused = true)]
async fn a_robot_on_another_floor_holds_no_place_once_it_is_off_the_roster() {
    let log = Log::new();
    let away = VdaRobot::new(&VdaSpec::new("VDA-01", (20.0, -10.0)), &log);
    away.says_it_is_on(Some("upper"));
    // Above the way of the other.
    away.says_it_is_at(Some((10.0, 0.0)));
    let here = VdaRobot::new(&VdaSpec::new("VDA-02", (-20.0, 0.0)), &log);
    let robots = vec![
        Arc::new(away.clone()) as Arc<dyn BenchRobot>,
        Arc::new(here.clone()),
    ];
    let mut bench = Bench::new(crossing(), robots, log);
    bench.start_fleet().await;
    bench.submit(moving("T-2", "K", "VDA-02"));
    bench.pass(Duration::from_mins(2)).await;
    assert!(here.standing().0 < 9.0, "it may stand there");
    only_on_the_roster(&mut bench, &here);
    bench
        .until(PATIENCE, "the other goes through", |b| {
            b.is_completed("T-2")
        })
        .await;
    assert!(away.orders_got().is_empty(), "sent work on another map");
}

/// It names another map from partway along its last drive on. Its way is kept for it while it
/// is on the roster, and nothing of it is once people say that it is not on this floor.
#[tokio::test(start_paused = true)]
async fn the_way_of_a_robot_that_left_the_map_is_free_once_it_is_off_the_roster() {
    let log = Log::new();
    let leaves = VdaRobot::new(&VdaSpec::new("VDA-01", (-20.0, 0.0)), &log);
    let other = VdaRobot::new(&VdaSpec::new("VDA-02", (20.0, -10.0)), &log);
    let robots = vec![
        Arc::new(leaves.clone()) as Arc<dyn BenchRobot>,
        Arc::new(other.clone()),
    ];
    let mut bench = Bench::new(crossing(), robots, log);
    bench.start_fleet().await;
    bench.submit(moving("T-1", "M", "VDA-01"));
    bench
        .until(PATIENCE, "it drives", |_| leaves.standing().0 > 0.0)
        .await;
    leaves.says_it_is_on(Some("upper"));
    bench
        .until(PATIENCE, "it is there", |b| b.is_completed("T-1"))
        .await;
    bench.submit(moving("T-2", "M", "VDA-02"));
    bench.pass(Duration::from_mins(2)).await;
    assert!(other.standing().0 > 11.0, "it is kept off it");
    // Taken along to the other floor.
    leaves.is_driven_by_hand(true);
    leaves.is_driven_to((-20.0, -30.0));
    bench.pass(Duration::from_mins(1)).await;
    assert!(leaves.standing().1 < -20.0, "it is gone");
    leaves.is_driven_by_hand(false);
    bench.pass(Duration::from_secs(5)).await;
    assert!(other.standing().0 > 11.0, "it is kept off it");
    only_on_the_roster(&mut bench, &other);
    bench
        .until(PATIENCE, "the other gets there", |b| b.is_completed("T-2"))
        .await;
}

/// A person has a robot that says little by itself. The fleet asks nothing of it, as the
/// standard has it, and does not take it for lost.
#[tokio::test(start_paused = true)]
async fn a_quiet_robot_left_to_a_person_is_neither_asked_nor_lost() {
    let log = Log::new();
    let spec = VdaSpec {
        more: "state_interval_s = 30.0",
        ..VdaSpec::new("VDA-01", (-20.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let mut bench = Bench::new(crossing(), vec![Arc::new(robot.clone())], log);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(70)).await;
    robot.is_driven_by_hand(true);
    bench.pass(Duration::from_secs(5)).await;
    let listed = robot.events().instant_action_states.len();
    for _ in 0..180 {
        bench.pass(Duration::from_secs(1)).await;
        let told = alarms(&bench);
        if told.iter().any(|c| c.contains("comms_lost")) {
            bench.fail("it is taken for lost");
        }
    }
    let asked = robot.events().instant_action_states.len() - listed;
    assert_eq!(asked, 0, "requests it had to refuse");
    robot.is_driven_by_hand(false);
    bench.submit(HostOrder::moving("T-1", "K"));
    bench
        .until(PATIENCE, "it works again", |b| b.is_completed("T-1"))
        .await;
}
