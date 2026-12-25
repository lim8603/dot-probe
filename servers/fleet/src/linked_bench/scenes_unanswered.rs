//! The scenes of what a robot was sent and may be driving, while the fleet has no word
//! of it: work called off just after the robot went out of reach, and work sent in the
//! tick the fleet is cut off in.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState};

use super::scenes::{crosses_behind, crossing, line_with_a_spur};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, Log};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);

/// The upstream withdraws the order of a robot that went out of reach too lately for the
/// fleet to take it for silent. The robot hears nothing of it and drives on over the
/// crossing, so its way is kept, with the fleet cut off meanwhile or not.
#[tokio::test(start_paused = true)]
async fn a_robot_just_out_of_reach_keeps_its_way_when_its_order_is_withdrawn() {
    for restarts in [false, true] {
        let log = Log::new();
        let first = VdaRobot::new(&VdaSpec::new("VDA-01", (-20.0, 0.0)), &log);
        let other = VdaRobot::new(&VdaSpec::new("VDA-02", (20.0, -10.0)), &log);
        let robots: Vec<Arc<dyn BenchRobot>> =
            vec![Arc::new(first.clone()), Arc::new(other.clone())];
        let mut bench = Bench::new(crossing(), robots, log);
        bench.start_fleet().await;
        bench.submit(HostOrder::moving("O-1", "K").pinned_to(Some("VDA-01".to_owned())));
        bench
            .until(PATIENCE, "the robot is let onto the crossing", |_| {
                let mut ahead = first.events().node_states.into_iter();
                first.events().driving && ahead.any(|node| node.node_id == "X" && node.released)
            })
            .await;
        bench.pass(Duration::from_secs(1)).await;
        first.lose_reach();
        bench.pass(Duration::from_secs(2)).await;
        bench.withdraw("O-1");
        bench
            .until(PATIENCE, "the withdrawal is carried out", |b| {
                b.state_of("O-1") == Some(HostOrderState::Cancelled)
            })
            .await;
        if restarts {
            bench.cut_fleet();
            bench.start_fleet().await;
        }
        let out_for = Some(Duration::from_secs(30));
        crosses_behind(&mut bench, &first, &other, out_for).await;
    }
}

/// The fleet is cut off in the tick that sends a drive out, and the robot that has the
/// drive is out of reach as the next run starts. No other robot is given it.
#[tokio::test(start_paused = true)]
async fn a_drive_sent_in_the_tick_a_fleet_is_cut_off_in_stays_with_its_robot() {
    for place in [Cut::Sent, Cut::Answered] {
        let log = Log::new();
        let robot = |serial, at| {
            let spec = VdaSpec {
                lag: Duration::ZERO,
                ..VdaSpec::new(serial, at)
            };
            VdaRobot::new(&spec, &log)
        };
        let (near, by) = (robot("VDA-01", (-5.0, 0.0)), robot("VDA-02", (10.0, 5.0)));
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(near.clone()), Arc::new(by.clone())];
        let mut bench = Bench::new(line_with_a_spur(), robots, log);
        bench.start_fleet().await;
        bench.submit(HostOrder::moving("O-1", "M"));
        bench.cut_fleet_at(place).await;
        assert!(!near.events().order_id.is_empty(), "{place:?}: it was sent");
        near.lose_reach();
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(10)).await;
        near.regain_reach();
        bench
            .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
            .await;
        assert!(
            by.events().order_id.is_empty(),
            "{place:?}: one robot does it"
        );
    }
}

/// The fleet is cut off in the tick that sends a robot to charge. The next run knows the
/// drive for its own: no alarm of work it knows nothing of stands.
#[tokio::test(start_paused = true)]
async fn a_move_of_the_fleets_own_sent_in_the_tick_it_is_cut_off_in_is_known_again() {
    for place in [Cut::Sent, Cut::Answered] {
        let log = Log::new();
        let spec = VdaSpec {
            charge: 25.0,
            lag: Duration::ZERO,
            ..VdaSpec::new("VDA-01", (-20.0, 0.0))
        };
        let robot = VdaRobot::new(&spec, &log);
        let mut bench = Bench::new(crossing(), vec![Arc::new(robot.clone())], log);
        bench.chargers = vec![("dock".to_owned(), (30.0, 0.0))];
        bench.start_fleet().await;
        bench.cut_fleet_at(place).await;
        let sent = robot.events().order_id;
        assert!(!sent.is_empty(), "{place:?}: it was sent");
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
        assert!(alarms.is_empty(), "{place:?}: {alarms:?}");
        assert_eq!(robot.events().order_id, sent, "{place:?}: it drives on");
    }
}
