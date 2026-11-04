//! A robot that stands at a node, at its path's end or to turn on the spot, comes
//! to its centre along its braking curve, in bounded time. See ADR-107.

use super::*;
use crate::path_follower::LegTuning;

const TICK_MS: u64 = 20;

/// How a path was driven: when it ended, s, how far from its last waypoint the
/// robot stood, m, and how far it moved in its last tick under way, m.
#[derive(Debug)]
struct Stand {
    done_s: f64,
    off_m: f64,
    last_step_m: f64,
}

fn drive(path: Vec<Waypoint>) -> Stand {
    let end = path.last().map(|wp| (wp.x, wp.y)).unwrap();
    let mut rt = make_runtime();
    rt.start_navigation(&TaskSpec::new(Uuid::new_v4(), "navigate"), path)
        .unwrap();
    let (mut t, mut last_step_m) = (0, 0.0);
    let mut last = (rt.x(), rt.y());
    while rt.run_state() != RobotRunState::Idle {
        assert!(t < 60_000, "the path never ended; at {last:?}");
        rt.tick(TICK_MS);
        t += TICK_MS;
        let now = (rt.x(), rt.y());
        let step = (now.0 - last.0).hypot(now.1 - last.1);
        if step > 0.0 {
            last_step_m = step;
        }
        last = now;
    }
    Stand {
        done_s: std::time::Duration::from_millis(t).as_secs_f64(),
        off_m: (last.0 - end.0).hypot(last.1 - end.1),
        last_step_m,
    }
}

/// Ends within the node stop of its waypoint, or past it by no more than its last
/// tick took it.
fn assert_on_centre(stand: &Stand) {
    assert!(
        stand.off_m <= LegTuning::default().node_stop_m + stand.last_step_m,
        "on the node's centre: {stand:?}"
    );
}

/// At its path's end the robot brakes onto the node's centre: coming down to the
/// distance left in m/s instead, it closes by half the way every 0.7 s, seconds
/// more on the last centimetres.
#[test]
fn a_stand_at_the_paths_end_is_reached_on_the_braking_curve() {
    let long = drive(vec![Waypoint::new(3.0, 0.0)]);
    assert_on_centre(&long);
    assert!(long.done_s <= 3.8, "3 m in bounded time: {long:?}");
    let short = drive(vec![Waypoint::new(0.3, 0.0)]);
    assert_on_centre(&short);
    assert!(short.done_s <= 1.3, "0.3 m in bounded time: {short:?}");
}

/// Where it turns on the spot onto the next leg, it brakes onto the node's centre
/// as well, and turns there.
#[test]
fn a_stand_to_turn_on_the_spot_is_reached_on_the_braking_curve() {
    let turned = drive(vec![Waypoint::new(2.0, 0.0), Waypoint::new(2.0, 2.0)]);
    assert_on_centre(&turned);
    assert!(
        turned.done_s <= 9.2,
        "two legs and a turn in bounded time: {turned:?}"
    );
}
