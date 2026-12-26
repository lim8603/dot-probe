//! The scenes of a robot brought back onto the network: it drives straight over the floor to
//! its node, and its way names that node alone.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use probe_world::{Polygon, Zone};

use super::scenes_misplaced::{accused, settling};
use super::scenes_places::ours_at;
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, Site};
use crate::clock;
use crate::fleet_core::tests::{node, square_zone, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);

/// Where a robot stands by `X`, facing it across the one link there.
const BY_X: (f64, f64) = (-0.9, 0.0);

/// A link from `X` at the origin to `Y`, and one from `S` to `N` that passes 5 m off `X`.
fn two_links() -> Site {
    let nodes = [("X", 0.0, 0.0), ("Y", 0.0, 20.0), ("S", -5.0, -15.0)];
    Site {
        nodes: nodes
            .into_iter()
            .chain([("N", -5.0, 15.0)])
            .map(|(id, x, y)| node(id, x, y))
            .collect(),
        links: [("X", "Y"), ("S", "N")]
            .iter()
            .flat_map(|(a, b)| two_way(a, a, b))
            .collect(),
        policy: r#"{"traffic":{"give_way_to":"wait_node"}}"#,
    }
}

/// A zone over [`BY_X`] and the link from `S` to `N`, short of `X`.
fn short_of_x() -> Zone {
    let corners = vec![[-8.0, -3.0], [-0.4, -3.0], [-0.4, 3.0], [-8.0, 3.0]];
    Zone {
        polygon: Polygon::new(corners),
        ..square_zone("Z", 0.0, 0.0)
    }
}

/// Lets `time` pass, in which `other` may not be let through the zone to `N`.
async fn kept_out_of_the_zone(bench: &mut Bench, other: &VdaRobot, time: Duration) {
    let from = clock::now();
    while clock::since(from) < time {
        bench.tick().await;
        let mut ahead = other.events().node_states.into_iter();
        if ahead.any(|node| node.node_id == "N" && node.released) {
            bench.fail("a robot is let into the zone another drives through");
        }
    }
}

/// The fleet is started anew while a robot out of reach drives back onto the network through
/// a zone its node does not lie in. Nobody else is let into that zone before the robot is
/// heard, however often the fleet starts. Heard again there it is believed at once, and as it
/// comes to its node the zone is free.
#[tokio::test(start_paused = true)]
async fn the_zone_a_robot_comes_back_through_is_kept_past_a_restart() {
    for (ours, heard_again) in [(true, false), (false, false), (false, true)] {
        let log = Log::new();
        let first = VdaRobot::new(&VdaSpec::new("VDA-01", BY_X), &log);
        let robot: Arc<dyn BenchRobot> = if ours {
            Arc::new(ours_at(BY_X, &log))
        } else {
            Arc::new(first.clone())
        };
        let other = VdaRobot::new(&VdaSpec::new("VDA-02", (-5.0, -15.0)), &log);
        let robots = vec![Arc::clone(&robot), Arc::new(other.clone())];
        let mut bench = Bench::new(two_links(), robots, log);
        bench.zones = vec![short_of_x()];
        for robot in bench.robots.clone() {
            bench.knows(&*robot);
        }
        bench.start_fleet().await;
        let under_way = |_: &Bench| robot.standing().0 > BY_X.0 + 0.2;
        bench.until(PATIENCE, "it is under way", under_way).await;
        robot.lose_reach();
        if !ours {
            // It stands in the zone from here on.
            first.pause_by_hand(true);
        }
        for _ in 0..2 {
            bench.cut_fleet();
            bench.start_fleet().await;
        }
        bench.submit(HostOrder::moving("O-2", "N").pinned_to(Some("VDA-02".to_owned())));
        if !heard_again {
            // The work of a robot that does not come back is given up.
            bench.may_give_up = true;
            kept_out_of_the_zone(&mut bench, &other, Duration::from_mins(3)).await;
            continue;
        }
        kept_out_of_the_zone(&mut bench, &other, Duration::from_secs(20)).await;
        assert!(robot.standing().0 < -0.4, "it stands in the zone");
        robot.regain_reach();
        for _ in 0..25 {
            bench.tick().await;
            assert!(!settling(&bench, robot.id()));
            assert_eq!(accused(&bench, robot.id()), None);
        }
        first.pause_by_hand(false);
        bench
            .until(PATIENCE, "the other is let through", |b| {
                b.is_completed("O-2")
            })
            .await;
        assert!(robot.standing().0 > -0.4, "it is out of the zone");
    }
}
