//! The scenes of a robot sent off from between two nodes: the link it is on is no link of
//! its route.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;

use super::scenes_misplaced::{accused, settling};
use super::scenes_places::ours_at;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);

/// Two links that cross at the origin with no node there: `W` to `E` and `S` to `N`.
fn crossed_links() -> Site {
    let nodes = [("W", -40.0, 0.0), ("E", 40.0, 0.0), ("S", 0.0, -15.0)];
    Site {
        nodes: nodes
            .into_iter()
            .chain([("N", 0.0, 15.0)])
            .map(|(id, x, y)| node(id, x, y))
            .collect(),
        links: [("W", "E"), ("S", "N")]
            .iter()
            .flat_map(|(a, b)| two_way(a, a, b))
            .collect(),
        policy: r#"{"traffic":{"give_way_to":"wait_node"}}"#,
    }
}

fn sent(bench: &mut Bench, order: &str, robot: &dyn BenchRobot, to: &str) {
    let serial = robot.declaration().serial_number;
    bench.submit(HostOrder::moving(order, to).pinned_to(Some(serial)));
}

/// Lets `time` pass, in which `other` may not be let across to `N`.
async fn kept_from_crossing(bench: &mut Bench, other: &VdaRobot, time: Duration) {
    let from = clock::now();
    while clock::since(from) < time {
        bench.tick().await;
        let mut ahead = other.events().node_states.into_iter();
        if ahead.any(|node| node.node_id == "N" && node.released) {
            bench.fail("a robot is let across the link another drives");
        }
    }
}

/// A robot is sent on from the middle of a link, and the fleet is started anew while it is
/// out of reach on that link. Nobody else is let across it before it is heard, whether it is
/// told that link in its order or not and however often the fleet starts. Heard again there,
/// it is believed at once, and both go on.
#[tokio::test(start_paused = true)]
async fn the_link_a_robot_set_off_on_is_kept_past_a_restart() {
    for (ours, heard_again) in [(true, false), (false, false), (false, true)] {
        let log = Log::new();
        let at = (-20.0, 0.0);
        let first = VdaRobot::new(&VdaSpec::new("VDA-01", at), &log);
        let robot: Arc<dyn BenchRobot> = if ours {
            Arc::new(ours_at(at, &log))
        } else {
            Arc::new(first.clone())
        };
        let other = VdaRobot::new(&VdaSpec::new("VDA-02", (0.0, -15.0)), &log);
        let robots = vec![Arc::clone(&robot), Arc::new(other.clone())];
        let mut bench = Bench::new(crossed_links(), robots, log);
        for robot in bench.robots.clone() {
            bench.knows(&*robot);
        }
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        sent(&mut bench, "O-1", &*robot, "E");
        let under_way = |_: &Bench| robot.standing().0 > at.0 + 1.0;
        bench.until(PATIENCE, "it is under way", under_way).await;
        robot.lose_reach();
        if !ours {
            // It stands on the crossing from here on.
            let there = |_: &Bench| robot.standing().0 > -1.5;
            bench.until(PATIENCE, "it is there", there).await;
            first.pause_by_hand(true);
        }
        for _ in 0..2 {
            bench.cut_fleet();
            bench.start_fleet().await;
        }
        sent(&mut bench, "O-2", &other, "N");
        if !heard_again {
            // The work of a robot that does not come back is given up.
            bench.may_give_up = true;
            kept_from_crossing(&mut bench, &other, Duration::from_mins(3)).await;
            continue;
        }
        kept_from_crossing(&mut bench, &other, Duration::from_secs(20)).await;
        robot.regain_reach();
        for _ in 0..25 {
            bench.tick().await;
            assert!(!settling(&bench, robot.id()));
            assert_eq!(accused(&bench, robot.id()), None);
        }
        first.pause_by_hand(false);
        bench
            .until(PATIENCE, "both orders are done", |b| {
                b.is_completed("O-1") && b.is_completed("O-2")
            })
            .await;
    }
}
