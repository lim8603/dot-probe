//! The scenes of a robot that does not know where it is, and of the place a person sends it.

use std::sync::Arc;
use std::time::Duration;

use probe_fleet_interface::{PoseRefusal, PoseRefused};
use probe_host_interface::HostOrder;
use uuid::Uuid;

use super::robot::OurRobot;
use super::scenes_places::{FAR, before_the_crossing, crossing, ours_at};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, PAST_THE_WINDOW};
use crate::clock;
use crate::fleet_core::{PoseRequest, PoseRequestState, PoseSender};
use crate::snapshot::{PoseBlock, RobotSnapshot};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// The end of the way that leads onto the crossing: node `A`.
const ASIDE: (f64, f64) = (FAR.0 - 40.0, FAR.1);

/// The robot at `A` of either kind.
#[derive(Clone)]
enum Aside {
    Ours(OurRobot),
    Vda(VdaRobot),
}

impl Aside {
    fn robot(&self) -> Arc<dyn BenchRobot> {
        match self {
            Self::Ours(robot) => Arc::new(robot.clone()),
            Self::Vda(robot) => Arc::new(robot.clone()),
        }
    }

    fn id(&self) -> Uuid {
        self.robot().id()
    }

    /// How many places it was given so far.
    fn places_given(&self) -> usize {
        match self {
            Self::Ours(robot) => robot.places_given(),
            Self::Vda(robot) => robot.places_given(),
        }
    }
}

fn a_vda_robot(more: &'static str, log: &Arc<Log>) -> VdaRobot {
    let spec = VdaSpec {
        more,
        ..VdaSpec::new("VDA-01", ASIDE)
    };
    VdaRobot::new(&spec, log)
}

/// `first` at `A`, known to the fleet, and another robot before the crossing.
async fn with_another(first: &Aside, log: Arc<Log>) -> (Bench, VdaRobot) {
    let other = before_the_crossing(FAR, &log);
    let robots = vec![first.robot(), Arc::new(other.clone())];
    let mut bench = Bench::new(crossing(FAR), robots, log);
    bench.knows(&*first.robot());
    bench.knows(&other);
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(5)).await;
    (bench, other)
}

fn send(bench: &mut Bench, robot: &Aside, (x, y): (f64, f64)) -> Uuid {
    let by = PoseSender {
        sub: "u-1".to_owned(),
        role: "Operator".to_owned(),
    };
    let sent = bench.fleet().send_pose(robot.id(), (x, y, 0.0), by);
    sent.expect("a robot of the fleet, and a layout")
}

fn request(bench: &Bench, robot: &Aside) -> Option<PoseRequest> {
    let run = bench.run.as_ref().expect("a fleet runs");
    run.fleet.pose_request_of(robot.id()).cloned()
}

fn state(bench: &Bench, robot: &Aside) -> PoseRequestState {
    request(bench, robot).expect("one was sent").state
}

fn live(bench: &Bench, robot: &Aside) -> RobotSnapshot {
    let run = bench.run.as_ref().expect("a fleet runs");
    let mut live = run.fleet.robot_snapshots().into_iter();
    let live = live.find(|s| s.robot_id == robot.id());
    live.expect("a robot of the fleet")
}

/// Sends the place and returns what the robot said to it.
async fn answer(bench: &mut Bench, robot: &Aside, place: (f64, f64)) -> PoseRequest {
    let id = send(bench, robot, place);
    let over = |b: &Bench| {
        let state = state(b, robot);
        !matches!(state, PoseRequestState::Sent | PoseRequestState::Working)
    };
    let soon = Duration::from_secs(5);
    bench.until(soon, "the place is answered", over).await;
    let request = request(bench, robot).expect("one was sent");
    assert_eq!(request.id, id);
    assert!(request.answered_ms.is_some());
    request
}

fn order(bench: &mut Bench, order: &str, serial: &str, to: &str) {
    bench.submit(HostOrder::moving(order, to).pinned_to(Some(serial.to_owned())));
}

/// Lets `time` pass, in which `other` may not be let onto `node`.
async fn kept_off(bench: &mut Bench, other: &VdaRobot, node: &str, time: Duration) {
    let from = clock::now();
    while clock::since(from) < time {
        bench.tick().await;
        let mut ahead = other.events().node_states.into_iter();
        if ahead.any(|n| n.node_id == node && n.released) {
            bench.fail("a robot is let onto the node another stands at");
        }
    }
}

/// A lost robot is sent a place where it is not. It stays lost, that place keeps no other
/// robot from the node there, and the lost one keeps the node it stood at when it last
/// knew. Sent the place it stands at, it finds itself, and is given work again.
///
/// Our robot takes the wrong place and says it is there, not localized. The other says why
/// it does not take it.
#[tokio::test(start_paused = true)]
async fn a_lost_robot_finds_itself_by_the_place_it_is_sent() {
    for vda in [false, true] {
        let log = Log::new();
        let first = if vda {
            Aside::Vda(a_vda_robot("start_lost = true", &log))
        } else {
            Aside::Ours(ours_at(ASIDE, &log))
        };
        let (mut bench, other) = with_another(&first, log).await;
        if let Aside::Ours(robot) = &first {
            robot.loses_itself();
            bench.pass(Duration::from_secs(1)).await;
        }
        assert!(!live(&bench, &first).localized);

        let wrong = answer(&mut bench, &first, FAR).await;
        if vda {
            let words = "the robot does not recognize the place";
            assert_eq!(wrong.state, PoseRequestState::Refused);
            assert_eq!(wrong.refused.text.as_deref(), Some(words));
        } else {
            assert_eq!(wrong.state, PoseRequestState::Taken);
            let there = |b: &Bench| (live(b, &first).x - FAR.0).abs() < 0.1;
            bench
                .until(PATIENCE, "it says the wrong place", there)
                .await;
        }
        order(&mut bench, "O-2", "VDA-02", "C");
        bench
            .until(Duration::from_secs(30), "the other is let past", |b| {
                b.is_completed("O-2")
            })
            .await;
        order(&mut bench, "O-3", "VDA-02", "A");
        kept_off(&mut bench, &other, "A", Duration::from_mins(1)).await;
        assert!(!live(&bench, &first).localized);

        let right = answer(&mut bench, &first, (ASIDE.0 + 0.5, ASIDE.1)).await;
        assert_eq!(right.state, PoseRequestState::Taken);
        assert_eq!(right.refused, PoseRefused::default());
        bench
            .until(Duration::from_secs(10), "its place is believed", |b| {
                live(b, &first).localized
            })
            .await;
        assert_eq!(first.places_given(), 2, "each once");
        kept_off(&mut bench, &other, "A", Duration::from_secs(10)).await;
        let serial = first.robot().declaration().serial_number;
        order(&mut bench, "O-1", &serial, "B");
        bench
            .until(PATIENCE, "both orders are done", |b| {
                b.is_completed("O-1") && b.is_completed("O-3")
            })
            .await;
    }
}

/// Without anybody sending it a place, what a lost robot says of its place is left all the
/// same, for as long as it is lost.
#[tokio::test(start_paused = true)]
async fn a_lost_robot_holds_where_it_stood_and_not_where_it_says_it_is() {
    let log = Log::new();
    let robot = ours_at(ASIDE, &log);
    let first = Aside::Ours(robot.clone());
    let (mut bench, other) = with_another(&first, log).await;
    robot.loses_itself();
    robot.looks_for_itself_at(FAR);
    let there = |b: &Bench| (live(b, &first).x - FAR.0).abs() < 0.1;
    bench
        .until(PATIENCE, "it says the wrong place", there)
        .await;
    order(&mut bench, "O-3", "VDA-02", "A");
    kept_off(&mut bench, &other, "A", PAST_THE_WINDOW).await;
    assert!(!live(&bench, &first).localized);
}

/// One that knows where it is says how far off the place is. One on its way refuses any,
/// which is its own to judge: the fleet sends the place all the same.
#[tokio::test(start_paused = true)]
async fn our_robot_refuses_a_place_and_says_why() {
    let log = Log::new();
    let first = Aside::Ours(ours_at(ASIDE, &log));
    let (mut bench, _) = with_another(&first, log).await;
    let far = answer(&mut bench, &first, (ASIDE.0 + 3.0, ASIDE.1)).await;
    assert_eq!(far.state, PoseRequestState::Refused);
    assert_eq!(far.refused.refusal, Some(PoseRefusal::TooFar));
    assert_eq!(
        far.refused.off.map(|off| (off.mm, off.mrad)),
        Some((3_000, 0))
    );
    #[cfg(feature = "serve")]
    {
        let frame = crate::serve::build_update(bench.fleet(), 0, Vec::new());
        let live = frame.robots.iter().find(|r| r.robot_id == first.id());
        let live = serde_json::to_value(live.expect("in the frame")).unwrap();
        assert!(live["pose_blocked"].is_null());
        assert_eq!(
            live["pose_request"],
            serde_json::json!({
                "request_id": far.id, "x": ASIDE.0 + 3.0, "y": ASIDE.1, "theta": 0.0,
                "by": "u-1", "sent_ms": far.sent_ms, "answered_ms": far.answered_ms,
                "state": "refused", "refusal": "pose_too_far", "off_mm": 3_000, "off_mrad": 0,
                "robot_text": null,
            })
        );
    }

    order(&mut bench, "O-1", "OUR-01", "X");
    bench
        .until(PATIENCE, "it is on its way", |_| {
            first.robot().standing().0 > ASIDE.0 + 5.0
        })
        .await;
    assert_eq!(live(&bench, &first).pose_blocked(), None);
    let at = first.robot().standing();
    let driving = answer(&mut bench, &first, at).await;
    let expected = PoseRefused::because(PoseRefusal::WhileDriving);
    assert_eq!(driving.refused, expected);
    bench
        .until(PATIENCE, "it goes on", |b| b.is_completed("O-1"))
        .await;
}

/// A robot that takes a while says that it is at it, and has a minute for it in all.
#[tokio::test(start_paused = true)]
async fn a_robot_at_it_is_given_longer() {
    for (more, ends) in [
        (
            "start_lost = true\ninstant_action_phases = { running_s = 30.0 }",
            PoseRequestState::Taken,
        ),
        (
            "start_lost = true\ninstant_action_phases = { running_s = 90.0 }",
            PoseRequestState::NoAnswer,
        ),
    ] {
        let log = Log::new();
        let first = Aside::Vda(a_vda_robot(more, &log));
        let (mut bench, _) = with_another(&first, log).await;
        send(&mut bench, &first, ASIDE);
        bench.pass(Duration::from_secs(25)).await;
        assert_eq!(state(&bench, &first), PoseRequestState::Working);
        bench.pass(Duration::from_secs(40)).await;
        assert_eq!(state(&bench, &first), ends);
        bench.pass(Duration::from_secs(40)).await;
        assert_eq!(state(&bench, &first), ends, "a late answer is left");
        assert_eq!(first.places_given(), 1);
    }
}

/// A robot that cannot be told where it is, or that nobody hears, is sent nothing: not then,
/// and not once it is heard again.
#[tokio::test(start_paused = true)]
async fn a_robot_that_cannot_be_sent_a_place_is_sent_none() {
    let log = Log::new();
    let first = Aside::Vda(a_vda_robot("lacks = [\"initializePosition\"]", &log));
    let (mut bench, _) = with_another(&first, log).await;
    let blocked = live(&bench, &first).pose_blocked();
    assert_eq!(blocked, Some(PoseBlock::NotSupported));
    send(&mut bench, &first, ASIDE);
    let request = request(&bench, &first).expect("one was sent");
    assert_eq!(request.state, PoseRequestState::Refused);
    let expected = PoseRefused::because(PoseRefusal::NotSupported);
    assert_eq!(request.refused, expected);
    bench.pass(Duration::from_secs(5)).await;
    assert_eq!(first.places_given(), 0);

    for vda in [false, true] {
        let log = Log::new();
        let first = if vda {
            Aside::Vda(a_vda_robot("", &log))
        } else {
            Aside::Ours(ours_at(ASIDE, &log))
        };
        let (mut bench, _) = with_another(&first, log).await;
        assert_eq!(live(&bench, &first).pose_blocked(), None);
        // Gone, and not known to be yet: it is sent, and does not answer.
        first.robot().lose_reach();
        send(&mut bench, &first, ASIDE);
        bench.pass(Duration::from_secs(9)).await;
        assert_eq!(state(&bench, &first), PoseRequestState::Sent);
        bench.pass(Duration::from_secs(2)).await;
        assert_eq!(state(&bench, &first), PoseRequestState::NoAnswer);

        let gone = live(&bench, &first).pose_blocked();
        assert_eq!(gone, Some(PoseBlock::Offline));
        send(&mut bench, &first, ASIDE);
        assert_eq!(state(&bench, &first), PoseRequestState::NoAnswer);
        first.robot().regain_reach();
        bench.pass(Duration::from_secs(30)).await;
        assert_eq!(live(&bench, &first).pose_blocked(), None);
        assert_eq!(first.places_given(), 0);
        assert_eq!(state(&bench, &first), PoseRequestState::NoAnswer);
    }
}

/// A place sent takes the place of the one before, whose answer is left.
#[tokio::test(start_paused = true)]
async fn the_last_place_sent_is_the_one_answered() {
    for vda in [false, true] {
        let log = Log::new();
        let first = if vda {
            let more = "instant_action_phases = { waiting_s = 1.0 }";
            Aside::Vda(a_vda_robot(more, &log))
        } else {
            Aside::Ours(ours_at(ASIDE, &log))
        };
        let (mut bench, _) = with_another(&first, log).await;
        send(&mut bench, &first, FAR);
        bench.tick().await;
        let last = answer(&mut bench, &first, ASIDE).await;
        assert_eq!(first.places_given(), 2);
        assert_eq!(last.state, PoseRequestState::Taken);
        bench.pass(Duration::from_secs(5)).await;
        assert_eq!(request(&bench, &first), Some(last));
    }
}

/// A fleet started anew knows of no place sent before, sends none again, and leaves the
/// answer to one that got there.
#[tokio::test(start_paused = true)]
async fn a_restarted_fleet_forgets_the_place_sent() {
    for vda in [false, true] {
        for got_there in [false, true] {
            let log = Log::new();
            let first = if vda {
                Aside::Vda(a_vda_robot("", &log))
            } else {
                Aside::Ours(ours_at(ASIDE, &log))
            };
            let (mut bench, _) = with_another(&first, log).await;
            send(&mut bench, &first, ASIDE);
            let given = usize::from(got_there);
            if got_there {
                while first.places_given() == 0 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
            bench.cut_fleet();
            bench.start_fleet().await;
            bench.pass(Duration::from_secs(20)).await;
            assert_eq!(request(&bench, &first), None);
            assert_eq!(live(&bench, &first).pose_blocked(), None);
            assert_eq!(first.places_given(), given);
        }
    }
}
