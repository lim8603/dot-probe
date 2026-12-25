//! The scenes of the linked bench.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use probe_world::{RouteLink, RouteNode};

use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::fleet_core::tests::{node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);
const LAG: Duration = Duration::from_millis(100);

/// Nodes `N0` to `N11` in a line, 5 m apart, driven both ways.
fn line() -> Site {
    let name = |i: u32| format!("N{i}");
    let nodes: Vec<RouteNode> = (0..12)
        .map(|i| node(&name(i), 5.0 * f64::from(i), 0.0))
        .collect();
    let links: Vec<RouteLink> = (0..11)
        .flat_map(|i| two_way(&format!("L{i}"), &name(i), &name(i + 1)))
        .collect();
    Site {
        nodes,
        links,
        policy: "",
    }
}

fn stands_at(robot: &VdaRobot, (x, y): (f64, f64)) -> bool {
    let at = robot.standing();
    (at.0 - x).hypot(at.1 - y) < 0.1
}

/// The fleet is cut off with a robot on the way down the line and started again;
/// the robot does its work to the end, and nothing is left standing against it.
#[tokio::test(start_paused = true)]
async fn a_robot_drives_on_through_a_fleet_restart() {
    let log = Log::new();
    let spec = VdaSpec {
        serial: "VDA-01",
        at: (0.0, 0.0),
        lag: LAG,
    };
    let robot = VdaRobot::new(&spec, &log);
    let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("O-1", "N11"));

    bench
        .until(PATIENCE, "the robot is at N3", |_| {
            robot.events().last_node_id == "N3"
        })
        .await;
    let (_, row) = bench.ledger.under_way().next().expect("a row");
    assert!(
        row.contains(r#""route":["N0","N1""#),
        "the ledger holds the way the robot was sent: {row}"
    );
    bench.cut_fleet();
    bench.pass(GONE).await;
    assert!(!bench.is_completed("O-1"));
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
        .await;
    assert!(stands_at(&robot, (55.0, 0.0)), "{:?}", robot.standing());
    let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
    assert!(alarms.is_empty(), "{alarms:?}");
}
