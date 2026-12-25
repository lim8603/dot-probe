//! The scenes of what a robot was sent and may be driving, while the fleet has no word
//! of it: work called off just after the robot went out of reach, work sent in the tick the
//! fleet is cut off in, and work sent while the ledger writes late or not at all.

use std::sync::Arc;
use std::time::Duration;

use probe_alarm::Alarm;
use probe_host_interface::{HostOrder, HostOrderState};

use super::scenes::{crosses_behind, crossing, line_with_a_spur};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, Log};
use crate::fleet_core::LEDGER_STALLED_CODE;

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

/// A fleet with a robot near to the end of the order `O-1` and one farther off, both out of
/// reach since before the order came: it waits, and the ledger holds it.
async fn waits_for_a_robot() -> (Bench, VdaRobot, VdaRobot) {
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
    bench.pass(Duration::from_secs(2)).await;
    near.lose_reach();
    by.lose_reach();
    bench.pass(Duration::from_secs(15)).await;
    bench.submit(HostOrder::moving("O-1", "M"));
    bench.pass(Duration::from_secs(2)).await;
    (bench, near, by)
}

/// The ledger writes what it is handed late, and the fleet is cut off right after it sent
/// out a drive of an order the ledger held long before. The next run knows of the drive all
/// the same: its robot is out of reach as it starts, and no other is given it. However late
/// the ledger always is, the drive does go out.
#[tokio::test(start_paused = true)]
async fn a_drive_is_known_to_the_next_fleet_however_late_the_ledger_writes() {
    for lag in [100, 300, 700, 3_000].map(Duration::from_millis) {
        let (mut bench, near, by) = waits_for_a_robot().await;
        bench.ledger.lag = lag;
        near.regain_reach();
        let out = |_: &Bench| !near.events().order_id.is_empty();
        bench
            .until(Duration::from_secs(30), "the drive goes out", out)
            .await;
        bench.cut_fleet();
        near.lose_reach();
        by.regain_reach();
        bench.pass(GONE).await;
        bench.ledger.lag = Duration::ZERO;
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(10)).await;
        near.regain_reach();
        bench
            .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
            .await;
        assert!(
            by.events().order_id.is_empty(),
            "{lag:?}: one robot does it"
        );
    }
}

/// While the ledger writes nothing, no work of an order goes out, though it held the order
/// itself before, and an alarm says so. Once it writes again the work goes out.
#[tokio::test(start_paused = true)]
async fn no_drive_of_an_order_goes_out_while_the_ledger_writes_nothing() {
    let (mut bench, near, _) = waits_for_a_robot().await;
    bench.ledger.lag = Duration::from_hours(1);
    near.regain_reach();
    bench.pass(Duration::from_secs(40)).await;
    assert_eq!(near.events().order_id, "", "nothing says who has it");
    let told = |alarm: &Alarm| alarm.code.as_str() == LEDGER_STALLED_CODE;
    assert!(bench.fleet().active_alarms().any(told));
    bench.ledger.lag = Duration::ZERO;
    bench
        .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
        .await;
}

/// A move of the fleet's own carries out no order and waits for no ledger.
#[tokio::test(start_paused = true)]
async fn a_move_of_the_fleets_own_goes_out_while_the_ledger_writes_nothing() {
    let log = Log::new();
    let spec = VdaSpec {
        charge: 25.0,
        ..VdaSpec::new("VDA-01", (-20.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let mut bench = Bench::new(crossing(), vec![Arc::new(robot.clone())], log);
    bench.chargers = vec![("dock".to_owned(), (30.0, 0.0))];
    bench.ledger.lag = Duration::from_hours(1);
    bench.start_fleet().await;
    let out = |_: &Bench| !robot.events().order_id.is_empty();
    bench
        .until(Duration::from_secs(10), "it goes to charge", out)
        .await;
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
