//! The scenes of a payload the upstream gives another destination while a robot has it, over
//! a restart of the fleet too.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{
    HostEndReason, HostOrder, HostOrderState, HostOrderStep, HostPayloadLocation, HostStepKind,
};
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::scenes::line_with_a_spur;
use super::scenes_refused::{PATIENCE, WAITS_AT, is_at, loaded, loaded_on, restart};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, HOLDS_WHEN_WITHDRAWN, Log, Site};
use crate::fleet_core::DestinationRefusal;
use crate::fleet_core::tests::{node, two_way};

/// Where the order of [`loaded`] went first: the far end of the line.
const FIRST: (f64, f64) = (20.0, 0.0);
/// The far end of [`longer_line`].
const FAR: (f64, f64) = (30.0, 0.0);
/// Where its payload comes from.
const ORIGIN: (f64, f64) = (0.0, 0.0);
const REFUSES_AND_WAITS: &str = r#"{"payload_hold": {"on_cancel": "refuse_wait"}}"#;

fn sends(bench: &mut Bench, to: &str) {
    let sent = bench.send_elsewhere("T-1", to);
    sent.expect("a robot has the payload, and there is a way");
}

/// Goes on until the order has ended at `to`, and says how. The robot never comes nearer the
/// end of [`longer_line`] than `keeps_off`.
async fn ends_at(
    bench: &mut Bench,
    robot: &Arc<dyn BenchRobot>,
    to: (f64, f64),
    keeps_off: Option<f64>,
) -> HostOrderState {
    let from = crate::clock::now();
    loop {
        let (x, y) = robot.standing();
        let off = (x - FAR.0).hypot(y - FAR.1);
        assert!(keeps_off.is_none_or(|least| off > least), "{off} m from it");
        if let Some(state) = bench.state_of("T-1").filter(|state| state.is_final()) {
            assert!(is_at(robot, to), "{:?}", robot.standing());
            assert!(bench.held().is_empty());
            return state;
        }
        assert!(crate::clock::since(from) < PATIENCE, "it does not end");
        bench.tick().await;
    }
}

/// The line of [`line_with_a_spur`] with three nodes more on its way on from `X`, 5 m apart:
/// a robot at its start is not let drive to its end yet.
fn longer_line() -> Site {
    let mut site = line_with_a_spur();
    for node in site.nodes.iter_mut().filter(|n| n.id == "D") {
        node.position.x = FAR.0;
    }
    let ids = ["X", "Y1", "Y2", "Y3", "D"];
    let between = [("Y1", 15.0), ("Y2", 20.0), ("Y3", 25.0)];
    let between = between.iter().map(|(id, x)| node(id, *x, 0.0));
    site.nodes.extend(between);
    site.links.retain(|link| {
        !["X", "D"]
            .iter()
            .all(|id| [&link.from, &link.to].contains(&&(*id).to_owned()))
    });
    for pair in ids.windows(2) {
        let name = format!("{}{}", pair[0], pair[1]);
        site.links.extend(two_way(&name, pair[0], pair[1]));
    }
    site
}

/// Let drive so far and no farther, the robot turns off there, never on to the old place. One
/// let drive to its route's end goes there and comes back. A fleet that goes down as the change
/// is taken, or as the robot turns, leaves one that does the same.
#[tokio::test(start_paused = true)]
async fn a_robot_on_its_way_takes_the_payload_to_the_new_place() {
    for is_ours in [false, true] {
        for (past, keeps_off) in [(2.5, Some(5.0)), (13.0, None), (29.0, None)] {
            for restarts_after in [None, Some(0), Some(1), Some(3), Some(20)] {
                if restarts_after == Some(0) && past > 20.0 {
                    // It is there and done before a fleet runs that can be asked again.
                    continue;
                }
                let (mut bench, robot) = loaded_on(longer_line(), is_ours).await;
                bench
                    .until(PATIENCE, "it has come so far", |_| {
                        robot.standing().0 > past
                    })
                    .await;
                sends(&mut bench, "S");
                if let Some(ticks) = restarts_after {
                    for _ in 0..ticks {
                        bench.tick().await;
                    }
                    restart(&mut bench).await;
                }
                // Asked for anew once a fleet runs again, it finds the robot farther on.
                let keeps_off = keeps_off.filter(|_| restarts_after != Some(0));
                let state = ends_at(&mut bench, &robot, WAITS_AT, keeps_off).await;
                assert_eq!(state, HostOrderState::Completed);
                assert_eq!(
                    bench.changes["taken"], 1,
                    "{is_ours} {past} {restarts_after:?}"
                );
            }
        }
    }
}

/// The payload goes back to where it came from, and then on to where it was to go first.
#[tokio::test(start_paused = true)]
async fn a_payload_goes_back_to_its_origin_and_on_again() {
    for is_ours in [false, true] {
        let (mut bench, robot) = loaded(is_ours, "").await;
        sends(&mut bench, "M");
        bench
            .until(PATIENCE, "it comes back", |_| robot.standing().0 < 7.0)
            .await;
        bench.pass(Duration::from_secs(2)).await;
        if bench.state_of("T-1") == Some(HostOrderState::Processing) {
            sends(&mut bench, "S");
            sends(&mut bench, "D");
            let state = ends_at(&mut bench, &robot, FIRST, None).await;
            assert_eq!(state, HostOrderState::Completed);
        } else {
            assert!(is_at(&robot, ORIGIN));
        }
    }
}

/// The robot that waits at the wait node for a word of where its payload is to go sets off by
/// it, and a fleet started since has it go on.
#[tokio::test(start_paused = true)]
async fn a_robot_that_waits_sets_off_to_the_place_it_is_given() {
    for is_ours in [false, true] {
        for (to, at) in [("M", ORIGIN), ("D", FIRST)] {
            for restarts in [false, true] {
                let (mut bench, robot) = loaded(is_ours, REFUSES_AND_WAITS).await;
                bench.withdraw("T-1");
                bench
                    .until(PATIENCE, "it stands at the wait node", |b| {
                        is_at(&robot, WAITS_AT) && !b.held().is_empty()
                    })
                    .await;
                bench.pass(Duration::from_secs(5)).await;
                sends(&mut bench, to);
                bench.tick().await;
                if restarts {
                    restart(&mut bench).await;
                }
                let state = ends_at(&mut bench, &robot, at, None).await;
                assert_eq!(state, HostOrderState::Completed, "{is_ours} {to}");
            }
        }
    }
}

/// Withdrawn and held where it stopped, the order ends withdrawn at the place given since: not
/// asked again after a restart, though the robot has the payload off by then.
#[tokio::test(start_paused = true)]
async fn a_withdrawn_payload_ends_withdrawn_where_it_is_sent() {
    for is_ours in [false, true] {
        for restarts in [false, true] {
            let (mut bench, robot) = loaded(is_ours, HOLDS_WHEN_WITHDRAWN).await;
            bench.withdraw("T-1");
            bench
                .until(PATIENCE, "it is held", |b| !b.held().is_empty())
                .await;
            bench.pass(Duration::from_secs(3)).await;
            sends(&mut bench, "S");
            bench.pass(Duration::from_secs(1)).await;
            if restarts {
                restart(&mut bench).await;
                bench.pass(Duration::from_secs(1)).await;
                assert!(bench.held().is_empty(), "the withdrawal is not asked again");
            }
            let state = ends_at(&mut bench, &robot, WAITS_AT, None).await;
            assert_eq!(state, HostOrderState::Cancelled);
            let told = bench.orders["T-1"].as_ref().expect("told");
            assert_eq!(told.end_reason, Some(HostEndReason::UpstreamCancel));
            let there = HostPayloadLocation::Destination {
                target: Some("S".to_owned()),
            };
            assert_eq!(told.payload_location, Some(there));
        }
    }
}

/// The robot told to put the payload down does so there, whatever the upstream says then, and
/// the fleet refuses that: with the drop sent and not answered yet, and once it is under way.
#[tokio::test(start_paused = true)]
async fn a_payload_being_put_down_stays_there() {
    let log = Log::new();
    let spec = VdaSpec {
        // Longer than a tick: the answer to the drop is out for some.
        lag: Duration::from_millis(500),
        ..VdaSpec::new("VDA-01", (-5.0, 0.0))
    };
    let vda = VdaRobot::new(&spec, &log);
    let robot: Arc<dyn BenchRobot> = Arc::new(vda.clone());
    let mut bench = Bench::new(line_with_a_spur(), vec![Arc::clone(&robot)], log);
    bench.start_fleet().await;
    let steps = vec![
        HostOrderStep::new(HostStepKind::Pick, "M"),
        HostOrderStep::new(HostStepKind::Drop, "D"),
    ];
    bench.submit(HostOrder::new("T-1", "M", "D", "pallet").with_steps(steps));
    bench
        .until(PATIENCE, "it is near its end", |_| {
            robot.standing().0 > 19.5
        })
        .await;
    let drop_sent = |b: &Bench| {
        b.ledger
            .fleet_state(vda.id(), "unanswered")
            .is_some_and(|_| is_at(&robot, FIRST))
    };
    bench
        .until(PATIENCE, "its drop awaits the answer", drop_sent)
        .await;
    let answer = bench.send_elsewhere("T-1", "S");
    assert_eq!(answer, Err(DestinationRefusal::HandoverStarted));
    bench
        .until(PATIENCE, "it puts the payload down", |_| {
            let actions = vda.events().action_states;
            actions.iter().any(|action| !action.action_status.ended())
        })
        .await;
    let answer = bench.send_elsewhere("T-1", "S");
    assert_eq!(answer, Err(DestinationRefusal::HandoverStarted));
    let state = ends_at(&mut bench, &robot, FIRST, None).await;
    assert_eq!(state, HostOrderState::Completed);
}

/// The place the payload does not go to any more is another robot's: with the first standing
/// at its new place, the second comes there.
#[tokio::test(start_paused = true)]
async fn the_place_given_up_is_free_for_another() {
    let log = Log::new();
    let ours = |serial, at| {
        let spec = OurSpec {
            id: Uuid::new_v4(),
            serial,
            at,
            lag: Duration::from_millis(100),
            dials: Dials::BeforeThePort,
        };
        Arc::new(OurRobot::new(&spec, &log)) as Arc<dyn BenchRobot>
    };
    let (first, second) = (ours("OUR-01", (-5.0, 0.0)), ours("OUR-02", WAITS_AT));
    let robots = vec![Arc::clone(&first), Arc::clone(&second)];
    let mut bench = Bench::new(line_with_a_spur(), robots, Arc::clone(&log));
    bench.start_fleet().await;
    let to = |id: &str, from: &str, robot: &str| {
        HostOrder::new(id, from, "D", "pallet").pinned_to(Some(robot.to_owned()))
    };
    bench.submit(to("T-1", "M", "OUR-01"));
    bench
        .until(PATIENCE, "the first is on its way", |_| {
            first.standing().0 > 2.0
        })
        .await;
    bench.submit(to("T-2", "S", "OUR-02"));
    sends(&mut bench, "P");
    bench
        .until(PATIENCE, "the first is back", |b| b.is_completed("T-1"))
        .await;
    assert!(is_at(&first, (-5.0, 0.0)));
    bench
        .until(PATIENCE, "the second is where the first was to go", |b| {
            b.is_completed("T-2")
        })
        .await;
    assert!(is_at(&second, FIRST));
}

/// The fleet goes down between taking a change and writing it. The upstream had no answer and
/// asks again, and the payload goes where it says.
#[tokio::test(start_paused = true)]
async fn a_change_taken_and_not_written_is_asked_for_again() {
    for is_ours in [false, true] {
        let (mut bench, robot) = loaded(is_ours, "").await;
        sends(&mut bench, "S");
        assert_eq!(bench.ledger.destination_of("T-1").as_deref(), Some("D"));
        restart(&mut bench).await;
        let state = ends_at(&mut bench, &robot, WAITS_AT, None).await;
        assert_eq!(state, HostOrderState::Completed);
        assert_eq!(bench.ledger.destination_of("T-1"), None, "it has ended");
    }
}

/// The fleet goes down at each place of the tick that sends the robot to the new place.
#[tokio::test(start_paused = true)]
async fn a_fleet_lost_as_it_sends_the_robot_there_leaves_it_going() {
    for is_ours in [false, true] {
        for cut in [Cut::Written, Cut::Sent, Cut::Answered] {
            let (mut bench, robot) = loaded(is_ours, "").await;
            sends(&mut bench, "S");
            bench.cut_fleet_at(cut).await;
            bench.pass(Duration::from_secs(2)).await;
            bench.start_fleet().await;
            let state = ends_at(&mut bench, &robot, WAITS_AT, None).await;
            assert_eq!(state, HostOrderState::Completed, "{is_ours} {cut:?}");
        }
    }
}

/// The ledger is slow to write the change. Until it holds that the robot is not told to turn off:
/// were the fleet lost then, the next would send the payload to the old place.
#[tokio::test(start_paused = true)]
async fn a_robot_is_not_turned_off_before_the_change_is_written() {
    let log = Log::new();
    let spec = OurSpec {
        id: Uuid::new_v4(),
        serial: "OUR-01",
        at: (-5.0, 0.0),
        lag: Duration::from_millis(100),
        dials: Dials::BeforeThePort,
    };
    let ours = OurRobot::new(&spec, &log);
    let robot: Arc<dyn BenchRobot> = Arc::new(ours.clone());
    let mut bench = Bench::new(longer_line(), vec![Arc::clone(&robot)], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "M", "D", "pallet"));
    bench
        .until(PATIENCE, "the payload is on its way", |_| {
            robot.standing().0 > 2.0
        })
        .await;
    // Longer than it drives to where it may turn off.
    bench.ledger.lag = Duration::from_secs(19);
    sends(&mut bench, "S");
    while bench.ledger.destination_of("T-1").as_deref() != Some("S") {
        assert_eq!(ours.cancels_taken(), 0, "nothing holds the change yet");
        bench.tick().await;
    }
    bench.ledger.lag = Duration::ZERO;
    let state = ends_at(&mut bench, &robot, WAITS_AT, None).await;
    assert_eq!(state, HostOrderState::Completed);
}
