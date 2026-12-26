//! The scenes of two robots whose bodies would meet though their centres keep apart, which
//! the witness does not see: one longer than the other, or turning beside its way.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;

use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// The length and width of a robot, m.
const SMALL: (f64, f64) = (1.0, 0.8);
const LONG: (f64, f64) = (3.0, 0.8);

fn site(nodes: &[(&str, f64, f64)], links: &[(&str, &str)]) -> Site {
    Site {
        nodes: nodes.iter().map(|(id, x, y)| node(id, *x, *y)).collect(),
        links: links.iter().flat_map(|(a, b)| two_way(a, a, b)).collect(),
        policy: "",
    }
}

fn sent(bench: &mut Bench, order: &str, robot: &VdaRobot, to: &str) {
    let serial = robot.declaration().serial_number;
    bench.submit(HostOrder::moving(order, to).pinned_to(Some(serial)));
}

/// A robot's body: its centre, the way it faces, and its length and width, m.
type Body = ((f64, f64), f64, (f64, f64));

/// Whether two bodies are in one another: no axis of either has them apart.
fn in_one_another(a: Body, b: Body) -> bool {
    let axes = |theta: f64| [(theta.cos(), theta.sin()), (-theta.sin(), theta.cos())];
    let reach = |(_, theta, (length, width)): Body, (x, y): (f64, f64)| {
        let [(lx, ly), (wx, wy)] = axes(theta);
        (lx * x + ly * y).abs() * length / 2.0 + (wx * x + wy * y).abs() * width / 2.0
    };
    let (dx, dy) = (b.0.0 - a.0.0, b.0.1 - a.0.1);
    let mut both = axes(a.1).into_iter().chain(axes(b.1));
    both.all(|(x, y)| (dx * x + dy * y).abs() < reach(a, (x, y)) + reach(b, (x, y)))
}

/// Ticks until `done`, in which the bodies of the small robot and the long one may not meet.
async fn kept_apart(
    bench: &mut Bench,
    small: &VdaRobot,
    big: &VdaRobot,
    done: impl Fn(&Bench) -> bool,
) {
    let from = clock::now();
    while !done(bench) {
        if clock::since(from) >= PATIENCE {
            bench.fail("it takes too long");
        }
        bench.tick().await;
        let a = (small.standing(), small.faces(), SMALL);
        let b = (big.standing(), big.faces(), LONG);
        if in_one_another(a, b) {
            bench.fail(&format!("two robots are in one another: {a:?} and {b:?}"));
        }
    }
}

/// A long robot joins that stands beside the crossing of two links, short of where two of the
/// small robots known until then would meet. While the fleet works out what it meets on the
/// links, a small one is not let past it, whether its own size was entered or not. Once that
/// is known, the small one waits until the way is clear, and both do their work.
#[tokio::test(start_paused = true)]
async fn nobody_is_let_past_a_robot_of_a_size_yet_to_be_worked_out() {
    let nodes = [
        ("W", -12.0, 0.0),
        ("E", 12.0, 0.0),
        ("S", 0.0, -12.0),
        ("N", 0.0, 12.0),
    ];
    for size in [Some(SMALL), None] {
        let log = Log::new();
        let small = VdaSpec {
            size,
            ..VdaSpec::new("VDA-01", (-12.0, 0.0))
        };
        let big = VdaSpec {
            size: Some(LONG),
            faces: std::f64::consts::FRAC_PI_2,
            ..VdaSpec::new("VDA-02", (0.0, -1.7))
        };
        let (small, big) = (VdaRobot::new(&small, &log), VdaRobot::new(&big, &log));
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(small.clone()), Arc::new(big.clone())];
        let mut bench = Bench::new(site(&nodes, &[("W", "E"), ("S", "N")]), robots, log);
        bench.knows(&small);
        bench.knows(&big);
        bench.yet_to_join.insert(big.id());
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;

        let worked_out = bench.fleet().link_stretches_worked_out_again();
        bench.join(big.id()).await;
        bench.pass(Duration::from_secs(5)).await;
        sent(&mut bench, "O-1", &small, "E");
        let from = clock::now();
        let waited = |_: &Bench| clock::since(from) > Duration::from_secs(20);
        kept_apart(&mut bench, &small, &big, waited).await;
        assert!(small.standing().0 < -11.0, "it is let on: {size:?}");

        drop(worked_out);
        sent(&mut bench, "O-2", &big, "N");
        let done = |b: &Bench| b.is_completed("O-1") && b.is_completed("O-2");
        kept_apart(&mut bench, &small, &big, done).await;
    }
}

/// A robot is sent on from the middle of a link that is no link of its route, past a node
/// beside that link. A long robot that would turn round on that node is not let there
/// before the first has passed, wherever on the link that is as the long one is sent.
#[tokio::test(start_paused = true)]
async fn nobody_turns_beside_the_link_a_robot_set_off_on() {
    let nodes = [
        ("W", -50.0, 0.0),
        ("E", 10.0, 0.0),
        ("P", 0.0, 1.7),
        ("X", 14.0, 1.7),
    ];
    for at in [-23.0, -21.0, -19.0, -17.0, -15.0] {
        let log = Log::new();
        let small = VdaRobot::new(&VdaSpec::new("VDA-01", (-34.0, 0.0)), &log);
        let big = VdaSpec {
            size: Some(LONG),
            ..VdaSpec::new("VDA-02", (14.0, 1.7))
        };
        let big = VdaRobot::new(&big, &log);
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(small.clone()), Arc::new(big.clone())];
        let mut bench = Bench::new(site(&nodes, &[("W", "E"), ("P", "X")]), robots, log);
        bench.knows(&small);
        bench.knows(&big);
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        sent(&mut bench, "O-1", &small, "E");
        let there = |_: &Bench| small.standing().0 >= at;
        bench.until(PATIENCE, "it is under way", there).await;
        sent(&mut bench, "O-2", &big, "P");
        sent(&mut bench, "O-3", &big, "X");
        let done = |b: &Bench| ["O-1", "O-2", "O-3"].iter().all(|o| b.is_completed(o));
        kept_apart(&mut bench, &small, &big, done).await;
    }
}
