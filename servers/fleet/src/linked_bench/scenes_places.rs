//! The scenes of where the fleet takes a robot to stand: where it last said it stood,
//! localized, and nowhere while it never did.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;

use super::robot::{Dials, OurRobot, OurSpec};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);
/// Past the window a restarted fleet waits for its robots in, and short of the time an
/// order may stand still in.
const PAST_THE_WINDOW: Duration = Duration::from_secs(75);

/// Where the crossing lies in the scenes with a robot on it: far from the origin.
const FAR: (f64, f64) = (500.0, 500.0);

/// A way from `B` over `X` to `C`, and one from `A` that ends at `X`, both driven both
/// ways, with `X` at `x`. No robot is moved out of the way.
fn crossing(x: (f64, f64)) -> Site {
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
fn before_the_crossing(x: (f64, f64), log: &Arc<Log>) -> VdaRobot {
    VdaRobot::new(&VdaSpec::new("VDA-02", (x.0, x.1 - 10.0)), log)
}

fn sent_over_the_crossing(bench: &mut Bench) {
    bench.submit(HostOrder::moving("O-2", "C").pinned_to(Some("VDA-02".to_owned())));
}

/// Lets `time` pass, in which `other` may not be let onto the crossing.
async fn kept_off_the_crossing(bench: &mut Bench, other: &VdaRobot, time: Duration) {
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

fn ours_on_the_crossing(log: &Arc<Log>) -> OurRobot {
    let spec = OurSpec {
        serial: "OUR-01",
        at: FAR,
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
            let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(first.clone()), Arc::new(other)];
            let mut bench = Bench::new(crossing(x), robots, log);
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
