//! The scenes of what a robot was sent and may be driving, while the fleet has no word
//! of it: work called off just after the robot went out of reach or before it said it is on
//! it, work sent in the tick the fleet is cut off in, and a robot not heard for longer than
//! the window a restarted fleet waits for its robots in.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState};
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::scenes::{crosses_behind, crossing, line_with_a_spur};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, CLAIM_WINDOW, Cut, Log, PAST_THE_WINDOW, SOLUTION, Site};
use crate::clock;
use crate::fleet_core::tests::{link, node, two_way};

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

/// Whether an alarm that `robot` is not heard stands.
fn is_named_unheard(bench: &Bench, robot: Uuid) -> bool {
    let run = bench.run.as_ref().expect("a fleet runs");
    let mut alarms = run.fleet.active_alarms();
    alarms.any(|a| a.code.as_str() == "robot_comms_lost" && a.source == robot.to_string())
}

/// Lets `time` pass, in which `other` may not be let onto `X`.
async fn kept_off_x(bench: &mut Bench, other: &VdaRobot, time: Duration) {
    let from = clock::now();
    while clock::since(from) < time {
        bench.tick().await;
        let mut ahead = other.events().node_states.into_iter();
        if ahead.any(|node| node.node_id == "X" && node.released) {
            bench.fail("a robot is let onto a way another may have driven");
        }
    }
}

fn ours(serial: &'static str, at: (f64, f64), log: &Arc<Log>) -> OurRobot {
    let spec = OurSpec {
        id: Uuid::new_v4(),
        serial,
        at,
        lag: Duration::from_millis(300),
        dials: Dials::BeforeThePort,
    };
    OurRobot::new(&spec, log)
}

/// One of our robots answers that it takes a drive over the crossing and goes out of reach
/// before it says it is on it. Its order is withdrawn, before the fleet has that answer or
/// after. It hears nothing of that and drives on, so its way is kept until it is heard.
#[tokio::test(start_paused = true)]
async fn a_robot_that_only_answered_keeps_its_way_when_its_order_is_withdrawn() {
    for withdrawn_first in [false, true] {
        let log = Log::new();
        let first = ours("OUR-01", (-20.0, 0.0), &log);
        let other = VdaRobot::new(&VdaSpec::new("VDA-02", (20.0, -10.0)), &log);
        let robots: Vec<Arc<dyn BenchRobot>> =
            vec![Arc::new(first.clone()), Arc::new(other.clone())];
        let mut bench = Bench::new(crossing(), robots, log);
        bench.start_fleet().await;
        bench.pass(Duration::from_secs(5)).await;
        bench.submit(HostOrder::moving("O-1", "K").pinned_to(Some("OUR-01".to_owned())));
        bench
            .until(PATIENCE, "the robot has the drive", |_| {
                !first.says().executing_task.is_empty()
            })
            .await;
        if withdrawn_first {
            bench.withdraw("O-1");
            bench.tick().await;
        }
        first.lose_reach_once_answered();
        bench.pass(Duration::from_secs(1)).await;
        if !withdrawn_first {
            bench.withdraw("O-1");
        }
        bench
            .until(PATIENCE, "the withdrawal is carried out", |b| {
                b.state_of("O-1") == Some(HostOrderState::Cancelled)
            })
            .await;
        let heard = first.heard().expect("it was heard before");
        assert!(heard.executing_task.is_empty(), "never heard on it");
        bench.submit(HostOrder::moving("O-2", "C").pinned_to(Some("VDA-02".to_owned())));
        kept_off_x(&mut bench, &other, Duration::from_secs(40)).await;
        first.regain_reach();
        bench
            .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
            .await;
    }
}

/// A way of four links from `A` over `X` to `K`, driven one way so that no part of it is a
/// lane, and across it at `X` one from `B` to `C`.
fn far_crossing() -> Site {
    let along = ["A", "P", "Q", "X", "K"];
    let mut links: Vec<_> = along
        .windows(2)
        .map(|pair| link(&pair.concat(), pair[0], pair[1]))
        .collect();
    links.extend(two_way("BX", "B", "X"));
    links.extend(two_way("XC", "X", "C"));
    Site {
        nodes: (0..5u32)
            .map(|i| node(along[i as usize], 10.0 * f64::from(i), 0.0))
            .chain([node("B", 30.0, -10.0), node("C", 30.0, 10.0)])
            .collect(),
        links,
        policy: r#"{"traffic":{"give_way_to":"wait_node"}}"#,
    }
}

/// The robot `first`, sent from `A` to `X`, was let drive all the way there, was last heard
/// before `P`, and `goes` then. The fleet was started again without it, and the window that
/// waits for its robots in has passed since. Returns the bench, with the order of the other
/// to cross at `X` given.
async fn not_heard_past_the_window(
    first: Arc<dyn BenchRobot>,
    other: &VdaRobot,
    log: Arc<Log>,
    goes: impl Fn(),
) -> Bench {
    let id = first.id();
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::clone(&first), Arc::new(other.clone())];
    let serial = first.declaration().serial_number;
    let mut bench = Bench::new(far_crossing(), robots, log);
    // The work of the robot that does not come back is given up.
    bench.may_give_up = true;
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    bench.submit(HostOrder::moving("O-1", "X").pinned_to(Some(serial)));
    bench
        .until(PATIENCE, "it is under way", |_| first.standing().0 > 3.0)
        .await;
    assert!(first.standing().0 < 9.0, "two nodes short of X and more");
    goes();
    bench.pass(Duration::from_secs(1)).await;
    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("O-2", "C").pinned_to(Some("VDA-02".to_owned())));
    let short_of_it = CLAIM_WINDOW.saturating_sub(Duration::from_secs(10));
    kept_off_x(&mut bench, other, short_of_it).await;
    assert!(!is_named_unheard(&bench, id), "it may come yet");
    kept_off_x(&mut bench, other, PAST_THE_WINDOW).await;
    assert!(is_named_unheard(&bench, id), "a person is told who keeps X");
    assert_eq!(bench.state_of("O-1"), Some(HostOrderState::Failed));
    bench
}

/// A robot out of reach drives two nodes past where it was last heard and stands there.
/// The restarted fleet keeps the way it was let drive for as long as it does not hear it,
/// and says so. Heard again, it stands where it does, and moves on when it is sent.
#[tokio::test(start_paused = true)]
async fn a_robot_not_heard_past_the_window_keeps_the_way_it_was_let_drive() {
    let log = Log::new();
    let first = VdaRobot::new(&VdaSpec::new("VDA-01", (0.0, 0.0)), &log);
    let other = VdaRobot::new(&VdaSpec::new("VDA-02", (30.0, -10.0)), &log);
    let goes = || first.lose_reach();
    let robot: Arc<dyn BenchRobot> = Arc::new(first.clone());
    let mut bench = not_heard_past_the_window(robot, &other, log, goes).await;
    assert!((first.standing().0 - 30.0).abs() < 0.3, "it stands on X");
    first.regain_reach();
    kept_off_x(&mut bench, &other, Duration::from_secs(20)).await;
    assert!(!is_named_unheard(&bench, first.id()), "it is heard");
    bench.submit(HostOrder::moving("O-3", "K").pinned_to(Some("VDA-01".to_owned())));
    bench
        .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
        .await;
}

/// The robot lost its power on its way, and people carry it off. Off the roster, it keeps
/// its way no longer, and nobody is told to look for it.
#[tokio::test(start_paused = true)]
async fn a_robot_taken_off_the_roster_unheard_lets_its_way_go() {
    let log = Log::new();
    let first = ours("OUR-01", (0.0, 0.0), &log);
    let other = VdaRobot::new(&VdaSpec::new("VDA-02", (30.0, -10.0)), &log);
    let goes = || first.power_cut();
    let robot: Arc<dyn BenchRobot> = Arc::new(first.clone());
    let mut bench = not_heard_past_the_window(robot, &other, log, goes).await;
    assert!(first.standing().0 < 10.0, "it stands well short of X");
    let roster = vec![other.declaration()];
    bench.fleet().apply_robot_roster(SOLUTION, roster, None);
    bench
        .until(PATIENCE, "the other gets across", |b| b.is_completed("O-2"))
        .await;
    assert!(!is_named_unheard(&bench, first.id()));
}

/// What a robot was sent in the tick the fleet was cut off in stays with it past the window
/// too: no other robot is given it, and an alarm names the robot it waits for. That robot
/// does it once it is heard, or stops it if the order was withdrawn meanwhile.
#[tokio::test(start_paused = true)]
async fn a_drive_with_no_answer_stays_with_its_robot_past_the_window() {
    for withdrawn in [false, true] {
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
        bench.cut_fleet_at(Cut::Sent).await;
        assert!(!near.events().order_id.is_empty(), "it was sent");
        near.lose_reach();
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench.pass(PAST_THE_WINDOW).await;
        assert!(by.events().order_id.is_empty(), "no other is given it");
        assert!(is_named_unheard(&bench, near.id()));
        let way = |b: &Bench| b.ledger.fleet_state(near.id(), "unheard_way").is_some();
        if withdrawn {
            bench.withdraw("O-1");
            bench
                .until(PATIENCE, "the withdrawal is carried out", |b| {
                    b.state_of("O-1") == Some(HostOrderState::Cancelled)
                })
                .await;
        }
        bench.pass(PAST_THE_WINDOW).await;
        assert!(way(&bench), "its way is kept");
        assert!(is_named_unheard(&bench, near.id()));
        assert!(by.events().order_id.is_empty(), "no other is given it");
        near.regain_reach();
        bench
            .until(PATIENCE, "its way is let go", |b| !way(b))
            .await;
        bench.submit(HostOrder::moving("O-2", "P").pinned_to(Some("VDA-01".to_owned())));
        bench
            .until(PATIENCE, "it does its next order", |b| {
                b.is_completed("O-2")
            })
            .await;
        assert_eq!(bench.is_completed("O-1"), !withdrawn);
        assert!(!is_named_unheard(&bench, near.id()));
        assert!(by.events().order_id.is_empty(), "one robot does it");
    }
}
