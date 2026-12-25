//! The scenes of the linked bench.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostStepKind};
use probe_vda_robot::message::ActionStatus;
use probe_world::{RouteLink, RouteNode};
use serde_json::json;

use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, Log, Site};
use crate::fleet_core::tests::{link, node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);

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

/// `P`, `M`, `X` and `D` in a line, all driven both ways, and `S` on a spur off `X`: a
/// robot at `P` is the nearer to `M`, one at `S` to `D`, and neither is in the other's
/// way there.
fn line_with_a_spur() -> Site {
    Site {
        nodes: vec![
            node("P", -5.0, 0.0),
            node("M", 0.0, 0.0),
            node("X", 10.0, 0.0),
            node("D", 20.0, 0.0),
            node("S", 10.0, 5.0),
        ],
        links: [("P", "M"), ("M", "X"), ("X", "D"), ("X", "S")]
            .iter()
            .flat_map(|(a, b)| two_way(&format!("{a}{b}"), a, b))
            .collect(),
        policy: "",
    }
}

/// A lane of one link, `E1` to `E2`, driven both ways, and a way round it by `O` and
/// `K`: `P` leads onto `E1`, `Q` onto `E2`, and `G` lies past both. No robot is
/// moved out of the way, as the site keeps those that step aside to wait nodes and
/// has none.
fn lane_with_a_way_round() -> Site {
    Site {
        nodes: vec![
            node("P", -4.0, 0.0),
            node("E1", 0.0, 0.0),
            node("E2", 4.0, 0.0),
            node("O", 0.0, -4.0),
            node("Q", 4.0, 4.0),
            node("G", 8.0, 0.0),
            node("K", 8.0, -4.0),
        ],
        links: [
            two_way("E", "E1", "E2").to_vec(),
            vec![
                link("PE1", "P", "E1"),
                link("E1O", "E1", "O"),
                link("QE2", "Q", "E2"),
                link("E2G", "E2", "G"),
                link("OK", "O", "K"),
                link("KG", "K", "G"),
            ],
        ]
        .concat(),
        policy: r#"{"traffic":{"give_way_to":"wait_node"}}"#,
    }
}

fn stands_at(robot: &VdaRobot, (x, y): (f64, f64)) -> bool {
    let at = robot.standing();
    (at.0 - x).hypot(at.1 - y) < 0.1
}

/// The fleet is cut off with a robot on the way down the line and started again;
/// the robot does its work to the end. Returns the bench as that leaves it.
async fn restarted_on_the_way(most_nodes: Option<usize>) -> Bench {
    let log = Log::new();
    let spec = VdaSpec {
        serial: "VDA-01",
        at: (0.0, 0.0),
        lag: Duration::from_millis(100),
        most_nodes,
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
    let ahead = robot.events().node_states;
    assert_eq!(
        ahead.iter().any(|n| n.node_id == "N11"),
        most_nodes.is_none(),
        "it knows its whole way unless its limit keeps the end from it"
    );
    let orders = bench.ledger.under_way(&[robot.id()]);
    assert!(
        orders[0].text.contains(r#""route":["N0","N1""#),
        "the ledger holds the way the robot was sent: {}",
        orders[0].text
    );
    bench.cut_fleet();
    bench.pass(GONE).await;
    assert!(!bench.is_completed("O-1"));
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
        .await;
    assert!(stands_at(&robot, (55.0, 0.0)), "{:?}", robot.standing());
    bench
}

/// The fleet is cut off at each place inside the tick that sends an order's work out, or
/// hears of it first. The robot that was to do it does, and the one that stands by gets
/// no part of it.
#[tokio::test(start_paused = true)]
async fn an_order_is_done_by_its_robot_wherever_in_a_tick_the_fleet_is_cut_off() {
    for place in [Cut::Written, Cut::Sent, Cut::Answered] {
        let log = Log::new();
        let robot = |serial, at| {
            let spec = VdaSpec {
                serial,
                at,
                // It has the order before a tick stops waiting for its answer.
                lag: Duration::ZERO,
                most_nodes: None,
            };
            VdaRobot::new(&spec, &log)
        };
        let (near, by) = (robot("VDA-01", (-5.0, 0.0)), robot("VDA-02", (10.0, 5.0)));
        let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(near.clone()), Arc::new(by.clone())];
        let mut bench = Bench::new(line_with_a_spur(), robots, log);
        bench.start_fleet().await;
        bench.submit(HostOrder::moving("O-1", "M"));
        bench.cut_fleet_at(place).await;
        assert_eq!(
            near.events().order_id.is_empty(),
            place == Cut::Written,
            "{place:?}: the robot has the order once it was sent"
        );
        let orders = bench.ledger.under_way(&[near.id()]);
        assert!(
            !orders[0].text.contains(&near.id().to_string()),
            "{place:?}: the order is not written as anyone's: {}",
            orders[0].text
        );
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench
            .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
            .await;
        assert!(stands_at(&near, (0.0, 0.0)), "{:?}", near.standing());
        assert!(
            by.events().order_id.is_empty(),
            "{place:?}: one robot does it"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_robot_drives_on_through_a_fleet_restart() {
    let mut bench = restarted_on_the_way(None).await;
    let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
    assert!(alarms.is_empty(), "nothing is left standing: {alarms:?}");
}

/// The upstream withdraws an order and hears that it was heard; the fleet is cut off
/// before a tick carries that out. The next run does.
#[tokio::test(start_paused = true)]
async fn a_withdrawal_no_tick_carried_out_stands_after_a_restart() {
    let log = Log::new();
    let spec = VdaSpec {
        serial: "VDA-01",
        at: (0.0, 0.0),
        lag: Duration::from_millis(100),
        most_nodes: None,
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
    bench.withdraw("O-1");
    bench.cut_fleet();
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "the withdrawal is carried out", |b| {
            b.state_of("O-1") == Some(HostOrderState::Cancelled)
        })
        .await;
    bench.submit(HostOrder::moving("O-2", "N0"));
    bench
        .until(PATIENCE, "the robot does its next order", |b| {
            b.is_completed("O-2")
        })
        .await;
    assert!(stands_at(&robot, (0.0, 0.0)), "{:?}", robot.standing());
}

/// Two robots on [`line_with_a_spur`]: one nearer to `M`, where payloads are taken up,
/// the other nearer to `D`, where they go.
fn carrier_and_another(log: &Arc<Log>) -> (VdaRobot, VdaRobot, Vec<Arc<dyn BenchRobot>>) {
    let robot = |serial, at| {
        let spec = VdaSpec {
            serial,
            at,
            lag: Duration::from_millis(100),
            most_nodes: None,
        };
        VdaRobot::new(&spec, log)
    };
    let (carrier, other) = (robot("VDA-A", (-5.0, 0.0)), robot("VDA-B", (10.0, 5.0)));
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(carrier.clone()), Arc::new(other.clone())];
    (carrier, other, robots)
}

fn step(kind: HostStepKind, target: &str) -> HostOrderStep {
    HostOrderStep::new(kind, target)
}

/// A payload is taken to where it goes by the robot that took it up, people loading it
/// or its own pick, though the fleet is cut off on the way and another robot stands
/// nearer.
#[tokio::test(start_paused = true)]
async fn a_payload_goes_on_with_its_robot_through_a_fleet_restart() {
    let picked = vec![step(HostStepKind::Pick, "M"), step(HostStepKind::Drop, "D")];
    for steps in [Vec::new(), picked] {
        let log = Log::new();
        let (carrier, _, robots) = carrier_and_another(&log);
        let mut bench = Bench::new(line_with_a_spur(), robots, log);
        bench.start_fleet().await;
        bench.submit(HostOrder::new("T-1", "M", "D", "pallet").with_steps(steps));
        bench
            .until(PATIENCE, "the payload is on its way", |_| {
                carrier.standing().0 > 5.0
            })
            .await;
        bench.cut_fleet();
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench
            .until(PATIENCE, "the payload is where it goes", |b| {
                b.is_completed("T-1")
            })
            .await;
        assert!(stands_at(&carrier, (20.0, 0.0)), "{:?}", carrier.standing());
        assert!(carrier.events().loads.is_empty(), "it is off the robot");
    }
}

/// The payload is loaded and the drive that takes it on is about to go out, or just did,
/// as the fleet is cut off. Wherever that is in the tick, the drive goes to the robot
/// that stands with the payload, not to the one nearer to where it goes.
#[tokio::test(start_paused = true)]
async fn a_payloads_drive_goes_to_its_robot_wherever_in_a_tick_the_fleet_is_cut_off() {
    for place in [Cut::Written, Cut::Sent, Cut::Answered] {
        let log = Log::new();
        let (carrier, other, robots) = carrier_and_another(&log);
        let mut bench = Bench::new(line_with_a_spur(), robots, log);
        bench.start_fleet().await;
        bench.submit(HostOrder::new("T-1", "M", "D", "pallet"));
        bench
            .until(PATIENCE, "the robot is at the payload", |_| {
                stands_at(&carrier, (0.0, 0.0))
            })
            .await;
        bench.cut_fleet_at(place).await;
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench
            .until(PATIENCE, "the payload is where it goes", |b| {
                b.is_completed("T-1")
            })
            .await;
        assert!(stands_at(&carrier, (20.0, 0.0)), "{:?}", carrier.standing());
        assert!(stands_at(&other, (10.0, 5.0)), "{:?}", other.standing());
    }
}

/// An order ends with its payload aboard, taken up by the robot's own pick. The ledger
/// tells a fleet started later which robot carries it, until another order has it put
/// down.
#[tokio::test(start_paused = true)]
async fn a_payload_an_order_left_aboard_is_known_after_a_restart() {
    let log = Log::new();
    let (carrier, _, robots) = carrier_and_another(&log);
    let mut bench = Bench::new(line_with_a_spur(), robots, log);
    bench.start_fleet().await;
    let pick = vec![step(HostStepKind::Pick, "M")];
    bench.submit(HostOrder::new("T-1", "M", "M", "pallet").with_steps(pick));
    bench
        .until(PATIENCE, "the payload is taken up", |b| {
            b.is_completed("T-1")
        })
        .await;
    assert_eq!(carrier.events().loads.len(), 1, "it is aboard");
    bench.cut_fleet();
    bench.pass(GONE).await;
    assert_eq!(bench.ledger.read_back().laden, [carrier.id()]);
    bench.start_fleet().await;
    let drop = vec![step(HostStepKind::Drop, "D")];
    let order = HostOrder::new("T-2", "M", "D", "pallet").with_steps(drop);
    bench.submit(order.pinned_to(Some("VDA-A".to_owned())));
    bench
        .until(PATIENCE, "the payload is put down", |b| {
            b.is_completed("T-2")
        })
        .await;
    assert!(carrier.events().loads.is_empty(), "it is off the robot");
    assert!(bench.ledger.read_back().laden.is_empty());
}

/// An order withdrawn with its payload on the way is held for a person, and still is
/// after a restart.
#[tokio::test(start_paused = true)]
async fn a_payload_withdrawn_on_its_way_is_held_through_a_fleet_restart() {
    let log = Log::new();
    let (carrier, _, robots) = carrier_and_another(&log);
    let mut bench = Bench::new(line_with_a_spur(), robots, log);
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "M", "D", "pallet"));
    bench
        .until(PATIENCE, "the payload is on its way", |_| {
            carrier.standing().0 > 5.0
        })
        .await;
    bench.withdraw("T-1");
    let held = |bench: &Bench| {
        let held = bench.held();
        held.len() == 1 && held[0].robot_id == carrier.id().to_string()
    };
    bench.until(PATIENCE, "the payload is held", held).await;
    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench.pass(Duration::from_mins(2)).await;
    assert!(held(&bench), "{:?}", bench.held());
    let at = carrier.standing().0;
    assert!(
        at > 5.0 && at < 15.0,
        "it stands where it was told to: {at}"
    );
}

/// Each message to a robot that takes few nodes shows it the start of its way
/// alone, so it cannot say the rest to the fleet started next.
#[tokio::test(start_paused = true)]
async fn a_robot_that_takes_few_nodes_drives_on_through_a_fleet_restart() {
    restarted_on_the_way(Some(4)).await;
}

/// A robot blocked short of the lane is called off its drive, to be sent round. It
/// gives the order up, and the fleet is cut off before it hears so. The next run has
/// nobody's word on that order but the robot's list of what it was asked.
#[tokio::test(start_paused = true)]
async fn an_order_given_up_unheard_goes_out_again() {
    let log = Log::new();
    let robot = |serial, at| {
        let spec = VdaSpec {
            serial,
            at,
            // Longer than a tick: a tick then falls between what the robot does and
            // the fleet's hearing of it.
            lag: Duration::from_millis(300),
            most_nodes: None,
        };
        VdaRobot::new(&spec, &log)
    };
    let (blocked, in_the_way) = (robot("VDA-A", (-4.0, 0.0)), robot("VDA-B", (4.0, 4.0)));
    let robots: Vec<Arc<dyn BenchRobot>> =
        vec![Arc::new(blocked.clone()), Arc::new(in_the_way.clone())];
    let mut bench = Bench::new(lane_with_a_way_round(), robots, log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("B-1", "E2").pinned_to(Some("VDA-B".to_owned())));
    bench
        .until(PATIENCE, "the first robot has its order", |_| {
            !in_the_way.events().order_id.is_empty()
        })
        .await;
    bench.submit(HostOrder::moving("A-1", "G"));

    let given_up = || {
        let actions = blocked.events().instant_action_states;
        let mut cancels = actions.into_iter().filter(|a| {
            a.action_type == "cancelOrder" && a.action_status == ActionStatus::Finished
        });
        cancels.next().map(|a| a.action_id)
    };
    bench
        .until(PATIENCE, "the blocked robot gave its order up", |_| {
            given_up().is_some()
        })
        .await;
    let cancel = given_up().expect("a cancel");
    let heard = blocked.heard();
    let listed = heard["instantActionStates"].as_array().expect("a list");
    assert!(
        !listed
            .iter()
            .any(|a| a["actionId"] == json!(cancel) && a["actionStatus"] == json!("FINISHED")),
        "the fleet has not heard it: {listed:?}"
    );
    let order = blocked.events().order_id;
    let task = order.split('.').next().expect("the task of the order");
    let marks = bench.ledger.fleet_state(blocked.id(), "cancel_mark");
    assert!(
        marks.is_some_and(|marks| marks.contains(task)),
        "the ledger holds why the drive was called off: {marks:?}"
    );

    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "both orders are done", |b| {
            b.is_completed("A-1") && b.is_completed("B-1")
        })
        .await;
    assert!(stands_at(&blocked, (8.0, 0.0)), "{:?}", blocked.standing());
}
