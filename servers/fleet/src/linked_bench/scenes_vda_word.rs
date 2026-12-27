//! The scenes of what a VDA 5050 robot says of itself, or leaves the fleet to know: how
//! seldom it reports, which map it stands on, how fast it may drive from where it stands, and
//! that a person has it.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostStepKind};

use super::scenes::crossing;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, TICK};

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

/// A robot with two maps switched on stands on the one that is not the fleet's: it is given
/// no work, the fleet says why, and its place there holds nothing here.
#[tokio::test(start_paused = true)]
async fn a_robot_on_another_map_gets_no_work_and_holds_no_place() {
    let log = Log::new();
    // Above the way of the other, and beside it on the floor there.
    let away = VdaRobot::new(&VdaSpec::new("VDA-01", (20.0, -10.0)), &log);
    away.says_it_is_on(Some("upper"));
    away.says_it_is_at(Some((10.0, 0.0)));
    let here = VdaRobot::new(&VdaSpec::new("VDA-02", (-20.0, 0.0)), &log);
    let robots = vec![
        Arc::new(away.clone()) as Arc<dyn BenchRobot>,
        Arc::new(here.clone()),
    ];
    let mut bench = Bench::new(crossing(), robots, log);
    bench.start_fleet().await;
    let pinned = |order: &str, to: &str, serial: &str| {
        HostOrder::moving(order, to).pinned_to(Some(serial.to_owned()))
    };
    bench.submit(pinned("T-1", "K", "VDA-01"));
    // Its way leads over where the first would stand, were it on this map.
    bench.submit(pinned("T-2", "K", "VDA-02"));
    bench
        .until(PATIENCE, "the other goes through", |b| {
            b.is_completed("T-2")
        })
        .await;
    assert!(away.orders_got().is_empty(), "sent work on another map");
    let told = alarms(&bench);
    assert!(
        told.iter().any(|code| code == "VDA5050_MAP_NOT_ENABLED"),
        "{told:?}"
    );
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
