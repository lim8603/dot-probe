//! The scenes of the linked bench.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostStepKind};
use probe_vda_robot::message::ActionStatus;
use probe_world::{RouteLink, RouteNode};
use serde_json::json;

use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Cut, HOLDS_WHEN_WITHDRAWN, Log, PAST_THE_WINDOW, SOLUTION, Site, TICK};
use crate::clock;
use crate::fleet_core::tests::{link, node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);

/// `count` nodes in a line, `N0` on, `apart` metres from one to the next, driven both ways.
fn line_of(count: u32, apart: f64) -> Site {
    let name = |i: u32| format!("N{i}");
    let nodes: Vec<RouteNode> = (0..count)
        .map(|i| node(&name(i), apart * f64::from(i), 0.0))
        .collect();
    let links: Vec<RouteLink> = (0..count - 1)
        .flat_map(|i| two_way(&format!("L{i}"), &name(i), &name(i + 1)))
        .collect();
    Site {
        nodes,
        links,
        policy: "",
    }
}

/// Nodes `N0` to `N11` in a line, 5 m apart, driven both ways.
fn line() -> Site {
    line_of(12, 5.0)
}

/// `P`, `M`, `X` and `D` in a line, all driven both ways, and `S` on a spur off `X`: a
/// robot at `P` is the nearer to `M`, one at `S` to `D`, and neither is in the other's
/// way there.
pub(super) fn line_with_a_spur() -> Site {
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

/// `A`, `M`, `X` and `K` in a line, `A` further off than a robot drives in the time the
/// fleet waits for its answer, and across the line at `X` a way from `B` to `C`, all
/// driven both ways.
pub(super) fn crossing() -> Site {
    Site {
        nodes: vec![
            node("A", -20.0, 0.0),
            node("M", 10.0, 0.0),
            node("X", 20.0, 0.0),
            node("K", 30.0, 0.0),
            node("B", 20.0, -10.0),
            node("C", 20.0, 10.0),
        ],
        links: [("A", "M"), ("M", "X"), ("X", "K"), ("B", "X"), ("X", "C")]
            .iter()
            .flat_map(|(a, b)| two_way(&format!("{a}{b}"), a, b))
            .collect(),
        policy: "",
    }
}

fn stands_at(robot: &VdaRobot, (x, y): (f64, f64)) -> bool {
    let at = robot.standing();
    (at.0 - x).hypot(at.1 - y) < 0.1
}

/// The fleet is cut off with a robot on the way down the `line` to its end and started
/// again; the robot does its work to the end. `in_parts` says that one message to it
/// cannot take the whole way. Returns the bench as that leaves it.
async fn restarted_on_the_way(line: Site, most_nodes: Option<usize>, in_parts: bool) -> Bench {
    let log = Log::new();
    let spec = VdaSpec {
        most_nodes,
        ..VdaSpec::new("VDA-01", (0.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let end = line.nodes.last().expect("nodes");
    let (end, at) = (end.id.clone(), (end.position.x, end.position.y));
    let mut bench = Bench::new(line, vec![Arc::new(robot.clone())], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("O-1", end.as_str()));

    bench
        .until(PATIENCE, "the robot is at N3", |_| {
            robot.events().last_node_id == "N3"
        })
        .await;
    let ahead = robot.events().node_states;
    assert_eq!(
        ahead.iter().any(|n| n.node_id == end),
        !in_parts,
        "it knows its whole way unless a limit keeps the end from it"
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
    assert!(stands_at(&robot, at), "{:?}", robot.standing());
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
                // It has the order before a tick stops waiting for its answer.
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
    let mut bench = restarted_on_the_way(line(), None, false).await;
    let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
    assert!(alarms.is_empty(), "nothing is left standing: {alarms:?}");
}

/// The upstream withdraws an order and hears that it was heard; the fleet is cut off
/// before a tick carries that out. The next run does.
#[tokio::test(start_paused = true)]
async fn a_withdrawal_no_tick_carried_out_stands_after_a_restart() {
    let log = Log::new();
    let robot = VdaRobot::new(&VdaSpec::new("VDA-01", (0.0, 0.0)), &log);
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
    let robot = |serial, at| VdaRobot::new(&VdaSpec::new(serial, at), log);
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

/// A robot goes out of reach on its way to the pickup, stands there and is taken off the
/// roster: the other takes the payload to where it goes. In reach again, before the fleet is
/// started anew or after, the first says it is on its old order. It is told to stop, is no
/// stranger to the fleet, takes nothing up and does its next work.
#[tokio::test(start_paused = true)]
async fn a_robot_back_on_an_order_another_did_is_told_to_stop() {
    for restarted in [false, true] {
        let log = Log::new();
        let robot = |serial, at| VdaRobot::new(&VdaSpec::new(serial, at), &log);
        let (first, other) = (robot("VDA-A", (-25.0, 0.0)), robot("VDA-B", (10.0, 5.0)));
        let robots: Vec<Arc<dyn BenchRobot>> =
            vec![Arc::new(first.clone()), Arc::new(other.clone())];
        let mut site = line_with_a_spur();
        site.nodes.push(node("F", -25.0, 0.0));
        site.links.extend(two_way("FP", "F", "P"));
        let mut bench = Bench::new(site, robots, log.clone());
        // Out of reach it goes on a little: back, it is not where it was heard last.
        bench.may_accuse = true;
        bench.start_fleet().await;
        // The other is on work of its own as the order comes, or it would have it at once.
        bench.submit(HostOrder::moving("O-0", "D").pinned_to(Some("VDA-B".to_owned())));
        bench.tick().await;
        let steps = vec![step(HostStepKind::Pick, "M"), step(HostStepKind::Drop, "D")];
        bench.submit(HostOrder::new("T-1", "M", "D", "pallet").with_steps(steps));
        bench
            .until(PATIENCE, "the first is on its way", |_| {
                first.standing().0 > -22.0
            })
            .await;
        first.lose_reach();
        first.has_someone_in_its_field(true);
        let old = first.events().order_id;
        assert!(!old.is_empty(), "it is on the order");
        bench.pass(GONE * 3).await;
        let roster = vec![other.declaration()];
        bench.fleet().apply_robot_roster(SOLUTION, roster, None);
        bench
            .until(PATIENCE, "the other does the work", |b| {
                b.is_completed("T-1")
            })
            .await;
        assert!(stands_at(&other, (20.0, 0.0)), "{:?}", other.standing());

        if restarted {
            bench.cut_fleet();
            bench.pass(GONE).await;
            bench.start_fleet().await;
        } else {
            bench.name_robots();
        }
        first.has_someone_in_its_field(false);
        first.regain_reach();
        bench.submit(HostOrder::moving("O-2", "F").pinned_to(Some("VDA-A".to_owned())));
        bench
            .until(PATIENCE, "the first does its next work", |b| {
                let run = b.run.as_ref().expect("a fleet runs");
                let mut alarms = run.fleet.active_alarms();
                let stranger = alarms.find(|a| a.code.as_str() == "robot_task_mismatch");
                assert!(stranger.is_none(), "{restarted}: {stranger:?}");
                b.is_completed("O-2")
            })
            .await;
        assert!(first.reads_empty(), "{restarted}");
        assert!(stands_at(&first, (-25.0, 0.0)), "{:?}", first.standing());
    }
}

/// A robot whose factsheet lists the loads it handles is told with the pick and the drop
/// which it is: it says so of what it has aboard. One that lists none is told nothing of it.
#[tokio::test(start_paused = true)]
async fn a_robot_that_lists_its_loads_is_told_which_it_picks_up() {
    for (more, told) in [("load_types = [\"pallet\"]", Some("pallet")), ("", None)] {
        let log = Log::new();
        let spec = VdaSpec {
            more,
            ..VdaSpec::new("VDA-01", (-5.0, 0.0))
        };
        let robot = VdaRobot::new(&spec, &log);
        let mut bench = Bench::new(line_with_a_spur(), vec![Arc::new(robot.clone())], log);
        bench.start_fleet().await;
        let steps = vec![step(HostStepKind::Pick, "M"), step(HostStepKind::Drop, "D")];
        bench.submit(HostOrder::new("T-1", "M", "D", "pallet").with_steps(steps));
        bench
            .until(PATIENCE, "the payload is taken up", |_| {
                !robot.events().loads.is_empty()
            })
            .await;
        assert_eq!(robot.events().loads[0].load_type.as_deref(), told);
        bench
            .until(PATIENCE, "the payload is where it goes", |b| {
                b.is_completed("T-1")
            })
            .await;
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
    bench.site.policy = HOLDS_WHEN_WITHDRAWN;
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
    restarted_on_the_way(line(), Some(4), true).await;
}

/// The same with no limit of the robot's own, on a way longer than the hundred nodes any
/// message to one takes.
#[tokio::test(start_paused = true)]
async fn a_robot_on_a_way_of_many_nodes_drives_on_through_a_fleet_restart() {
    restarted_on_the_way(line_of(130, 1.0), None, true).await;
}

/// A robot blocked short of the lane is called off its drive, to be sent round, and has
/// given the order up: the fleet has not heard it yet. Returns the bench, that robot and
/// the one in its way.
async fn given_up_unheard() -> (Bench, VdaRobot, VdaRobot) {
    let log = Log::new();
    let robot = |serial, at| {
        let spec = VdaSpec {
            // Longer than a tick: a tick then falls between what the robot does and
            // the fleet's hearing of it.
            lag: Duration::from_millis(300),
            ..VdaSpec::new(serial, at)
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
    (bench, blocked, in_the_way)
}

/// The fleet is cut off before it hears that a robot gave its order up. The next run has
/// nobody's word on that order but the robot's list of what it was asked.
#[tokio::test(start_paused = true)]
async fn an_order_given_up_unheard_goes_out_again() {
    let (mut bench, blocked, _) = given_up_unheard().await;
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

/// The same with the ledger not told yet why the drive was called off, as with a fleet cut
/// off in the tick that sent the cancel; the robot lists it still, or was told to clear it.
#[tokio::test(start_paused = true)]
async fn an_order_given_up_unheard_goes_out_again_though_the_ledger_does_not_say_why() {
    for cleared in [false, true] {
        let (mut bench, blocked, _) = given_up_unheard().await;
        bench.cut_fleet();
        bench.ledger.forget(blocked.id(), "cancel_mark");
        if cleared {
            blocked.clears_its_list();
        }
        bench.pass(GONE).await;
        bench.start_fleet().await;
        bench
            .until(PATIENCE, "both orders are done", |b| {
                b.is_completed("A-1") && b.is_completed("B-1")
            })
            .await;
        assert!(stands_at(&blocked, (8.0, 0.0)), "{:?}", blocked.standing());
    }
}

/// The same, and a person has paused the robot meanwhile. It stands for longer than a
/// restarted fleet waits for work to be claimed, with nothing more to say of the order.
#[tokio::test(start_paused = true)]
async fn an_order_given_up_unheard_waits_for_its_robot_while_a_person_pauses_it() {
    let (mut bench, blocked, _) = given_up_unheard().await;
    bench.cut_fleet();
    blocked.pause_by_hand(true);
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench.pass(PAST_THE_WINDOW).await;
    assert!(stands_at(&blocked, (-4.0, 0.0)), "{:?}", blocked.standing());
    blocked.pause_by_hand(false);
    bench
        .until(PATIENCE, "both orders are done", |b| {
            b.is_completed("A-1") && b.is_completed("B-1")
        })
        .await;
    assert!(stands_at(&blocked, (8.0, 0.0)), "{:?}", blocked.standing());
}

/// The fleet hears that a robot gave its first drive up and is cut off as the drive is to
/// go out again. That robot is out of reach of the next run, which cannot tell that the
/// drive did not go out: it waits for the robot, until people take that off the roster.
/// Nothing is aboard it, so another robot does the order then.
#[tokio::test(start_paused = true)]
async fn a_first_drive_given_up_before_a_restart_goes_to_another_once_its_robot_is_taken_off() {
    let (mut bench, blocked, other) = given_up_unheard().await;
    bench.cut_fleet_at(Cut::Written).await;
    assert!(
        bench
            .ledger
            .under_way(&[])
            .iter()
            .any(|order| order.external_id == "A-1" && order.text.contains("Pending")),
        "the drive is to go out again"
    );
    blocked.lose_reach();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench.pass(PAST_THE_WINDOW).await;
    assert!(!bench.is_completed("A-1"), "it waits for its robot");
    let roster = vec![other.declaration()];
    bench.fleet().apply_robot_roster(SOLUTION, roster, None);
    bench
        .until(PATIENCE, "both orders are done", |b| {
            b.is_completed("A-1") && b.is_completed("B-1")
        })
        .await;
    assert!(stands_at(&other, (8.0, 0.0)), "{:?}", other.standing());
}

/// A robot goes out of reach with the drive to a payload just taken, and its answer never
/// comes. It is at the payload, loaded, when it is heard again: the drive that takes the
/// payload on is its own, not the nearer robot's.
#[tokio::test(start_paused = true)]
async fn the_robot_that_drove_to_the_payload_out_of_reach_takes_it_on() {
    let log = Log::new();
    let (carrier, other, robots) = carrier_and_another(&log);
    let mut bench = Bench::new(line_with_a_spur(), robots, log);
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "M", "D", "pallet"));
    bench
        .until(PATIENCE, "the robot has the drive", |_| {
            !carrier.events().order_id.is_empty()
        })
        .await;
    carrier.lose_reach();
    // Past the ten seconds the fleet waits for an answer.
    bench.pass(Duration::from_secs(15)).await;
    assert!(stands_at(&carrier, (0.0, 0.0)), "{:?}", carrier.standing());
    carrier.regain_reach();
    bench
        .until(PATIENCE, "the payload is where it goes", |b| {
            b.is_completed("T-1")
        })
        .await;
    assert!(stands_at(&carrier, (20.0, 0.0)), "{:?}", carrier.standing());
    assert!(stands_at(&other, (10.0, 5.0)), "{:?}", other.standing());
}

/// The fleet is cut off while it waits for the answer to a drive its robot has taken, and
/// that robot is out of reach as the next run starts: the drive goes to no other robot
/// meanwhile.
#[tokio::test(start_paused = true)]
async fn a_drive_awaiting_its_answer_at_a_restart_stays_with_its_robot() {
    let log = Log::new();
    let robot = |serial, at| {
        let spec = VdaSpec {
            // Its answer takes longer than the tick that follows the drive.
            lag: Duration::from_millis(300),
            ..VdaSpec::new(serial, at)
        };
        VdaRobot::new(&spec, &log)
    };
    let (near, other) = (robot("VDA-01", (0.0, 0.0)), robot("VDA-02", (10.0, 5.0)));
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(near.clone()), Arc::new(other.clone())];
    let mut bench = Bench::new(line_with_a_spur(), robots, log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("O-1", "P"));
    bench
        .until(PATIENCE, "the robot has the drive", |_| {
            !near.events().order_id.is_empty()
        })
        .await;
    let heard = near.heard();
    assert_eq!(heard["orderId"], json!(""), "the fleet has not heard so");
    bench.cut_fleet();
    near.lose_reach();
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(1)).await;
    assert!(
        near.events().driving,
        "it is on its way when it is heard again"
    );
    near.regain_reach();
    bench
        .until(PATIENCE, "the order is done", |b| b.is_completed("O-1"))
        .await;
    assert!(stands_at(&near, (-5.0, 0.0)), "{:?}", near.standing());
    assert!(other.events().order_id.is_empty(), "one robot does it");
}

/// The upstream withdraws an order whose robot has it, before the fleet heard that robot's
/// answer. The robot is told to stop, its answer takes nothing up, and it is free for the
/// next order.
#[tokio::test(start_paused = true)]
async fn an_order_withdrawn_before_its_answer_is_taken_up_by_nothing() {
    let log = Log::new();
    let spec = VdaSpec {
        lag: Duration::from_millis(300),
        ..VdaSpec::new("VDA-01", (0.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("O-1", "N11"));
    bench
        .until(PATIENCE, "the robot has the drive", |_| {
            !robot.events().order_id.is_empty()
        })
        .await;
    assert_eq!(
        robot.heard()["orderId"],
        json!(""),
        "and the fleet no answer"
    );
    bench.withdraw("O-1");
    bench
        .until(Duration::from_secs(1), "the robot is told to stop", |_| {
            let mut asked = robot.events().instant_action_states.into_iter();
            asked.any(|a| a.action_type == "cancelOrder")
        })
        .await;
    bench.pass(Duration::from_secs(5)).await;
    assert_eq!(bench.state_of("O-1"), Some(HostOrderState::Cancelled));
    bench.submit(HostOrder::moving("O-2", "N0"));
    bench
        .until(PATIENCE, "the robot does its next order", |b| {
            b.is_completed("O-2")
        })
        .await;
}

/// The same for the drive that takes a payload on: the order is held, and the robot
/// stands with the payload instead of driving on with it.
#[tokio::test(start_paused = true)]
async fn a_payloads_drive_withdrawn_before_its_answer_is_held_where_it_stands() {
    let log = Log::new();
    let spec = VdaSpec {
        lag: Duration::from_millis(300),
        ..VdaSpec::new("VDA-01", (0.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
    bench.site.policy = HOLDS_WHEN_WITHDRAWN;
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "N1", "N11", "pallet"));
    bench
        .until(PATIENCE, "the robot has the payload's drive", |_| {
            let events = robot.events();
            events.last_node_id == "N1" && !events.node_states.is_empty()
        })
        .await;
    bench.withdraw("T-1");
    bench
        .until(PATIENCE, "the payload is held", |b| b.held().len() == 1)
        .await;
    bench.pass(Duration::from_secs(40)).await;
    let at = robot.standing().0;
    assert!(at < 15.0, "it was told to stop: {at}");
}

/// Two robots at the [`crossing`]: one just got the drive from `A` over `X` to `K`, to
/// charge there or for an order, and the fleet has not heard so; one stands at `B`.
async fn about_to_cross(charges: bool) -> (Bench, VdaRobot, VdaRobot) {
    let log = Log::new();
    let spec = VdaSpec {
        charge: if charges { 25.0 } else { 100.0 },
        ..VdaSpec::new("VDA-01", (-20.0, 0.0))
    };
    let first = VdaRobot::new(&spec, &log);
    let other = VdaRobot::new(&VdaSpec::new("VDA-02", (20.0, -10.0)), &log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(first.clone()), Arc::new(other.clone())];
    let mut bench = Bench::new(crossing(), robots, log);
    bench.chargers = vec![("dock".to_owned(), (30.0, 0.0))];
    bench.start_fleet().await;
    if !charges {
        bench.submit(HostOrder::moving("O-1", "K").pinned_to(Some("VDA-01".to_owned())));
    }
    bench
        .until(PATIENCE, "the robot has its drive", |_| {
            !first.events().order_id.is_empty()
        })
        .await;
    assert_eq!(
        first.heard()["orderId"],
        json!(""),
        "and the fleet no answer"
    );
    (bench, first, other)
}

/// The upstream orders the other robot from `B` over the crossing. It is not let onto the
/// crossing while the first may still drive onto it. A first robot out of reach is in
/// reach again after `out_for`. Returns how near the two came to each other.
pub(super) async fn crosses_behind(
    bench: &mut Bench,
    first: &VdaRobot,
    other: &VdaRobot,
    out_for: Option<Duration>,
) -> f64 {
    bench.submit(HostOrder::moving("O-2", "C").pinned_to(Some("VDA-02".to_owned())));
    let from = clock::now();
    let mut out_for = out_for;
    let mut nearest = f64::INFINITY;
    while !bench.is_completed("O-2") {
        assert!(clock::since(from) < PATIENCE, "the other gets across");
        if out_for
            .take_if(|out_for| clock::since(from) >= *out_for)
            .is_some()
        {
            first.regain_reach();
        }
        bench.tick().await;
        let (at, others) = (first.standing(), other.standing());
        nearest = nearest.min((at.0 - others.0).hypot(at.1 - others.1));
        let onto_crossing = |robot: &VdaRobot| {
            let mut ahead = robot.events().node_states.into_iter();
            ahead.any(|node| node.node_id == "X" && node.released)
        };
        if onto_crossing(first) && onto_crossing(other) {
            bench.fail("both robots are let onto the crossing");
        }
    }
    nearest
}

/// A robot drives over the crossing out of reach, its answer to the drive still to come.
/// The way it was sent on is kept, whether it is heard again on that way or only once its
/// answer was given up on.
#[tokio::test(start_paused = true)]
async fn a_robot_out_of_reach_keeps_the_crossing_it_drives_over() {
    for charges in [true, false] {
        for out_for in [6, 13] {
            let (mut bench, first, other) = about_to_cross(charges).await;
            first.lose_reach();
            let out_for = Some(Duration::from_secs(out_for));
            crosses_behind(&mut bench, &first, &other, out_for).await;
        }
    }
}

/// The same with the fleet cut off, before it heard the robot's answer or after, and gone
/// for each of the seconds in `gone`. The next run keeps the way the robot was sent on,
/// whether it hears it at once or not at all for a while.
async fn restarted_over_the_crossing(gone: &[u64]) {
    for charges in [true, false] {
        for (answered, in_reach) in [(true, true), (true, false), (false, true), (false, false)] {
            for &gone in gone {
                let (mut bench, first, other) = about_to_cross(charges).await;
                if answered {
                    bench
                        .until(PATIENCE, "the fleet has the answer", |b| {
                            let unanswered = b.ledger.fleet_state(first.id(), "unanswered");
                            first.heard()["orderId"] != json!("") && unanswered.is_none()
                        })
                        .await;
                }
                bench.cut_fleet();
                if !in_reach {
                    first.lose_reach();
                }
                bench.pass(Duration::from_secs(gone)).await;
                bench.start_fleet().await;
                let out_for = (!in_reach).then_some(Duration::from_secs(20));
                let nearest = crosses_behind(&mut bench, &first, &other, out_for).await;
                assert!(
                    nearest > 5.0,
                    "charges {charges}, answered {answered}, in reach {in_reach}, gone {gone} s: {nearest:.1} m apart"
                );
            }
        }
    }
}

/// A robot stands at its charger for minutes with a task and no way to drive: it is not
/// taken for one that does not get on.
#[tokio::test(start_paused = true)]
async fn a_robot_that_charges_is_not_taken_for_stalled() {
    let (mut bench, first, _) = about_to_cross(true).await;
    let from = clock::now();
    while first.charge() < 0.6 {
        assert!(clock::since(from) < PATIENCE, "it charges");
        bench.tick().await;
        let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
        let stalled = alarms
            .iter()
            .any(|a| a.code.as_str() == "robot_drive_stalled");
        assert!(!stalled, "{alarms:?}");
    }
}

/// The robot is still far from the crossing as the next run starts, or about to come to it
/// just as the other would from where it stands.
#[tokio::test(start_paused = true)]
async fn a_restarted_fleet_keeps_the_crossing_a_robot_drives_over() {
    restarted_over_the_crossing(&[0, 12]).await;
}

#[tokio::test(start_paused = true)]
#[ignore = "takes half a minute: every second of the drive to the crossing"]
async fn a_restarted_fleet_keeps_the_crossing_whenever_it_starts() {
    let gone: Vec<u64> = (0..14).collect();
    restarted_over_the_crossing(&gone).await;
}

/// Nodes `N0` to `N11` in a line, `apart` metres from each other, driven one way, and a way
/// back round to the first.
fn line_with_a_way_back(apart: f64) -> Site {
    let mut site = line_of(12, apart);
    site.links = (0..11)
        .map(|i| link(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
        .collect();
    let end = 11.0 * apart;
    let back = [node("R1", end, -10.0), node("R0", 0.0, -10.0)];
    site.nodes.extend(back);
    let round = [("N11", "R1"), ("R1", "R0"), ("R0", "N0")];
    let round = round.map(|(a, b)| link(&format!("{a}{b}"), a, b));
    site.links.extend(round);
    site
}

/// What the way down a line of twelve nodes cost a robot.
struct Drove {
    took: Duration,
    /// How often it stood on its way with some of it still ahead, and how long in all.
    stands: u32,
    stood: Duration,
}

/// Has a robot that asks for `interval_s` between two orders drive down a line of nodes
/// `apart` metres from each other: to its end, or, `led`, most of the way behind a
/// robot that asks for no interval and sets off two nodes ahead of it.
async fn down_the_line(interval_s: f64, apart: f64, led: bool) -> Drove {
    let log = Log::new();
    let more = format!("minimum_order_interval_s = {interval_s:.1}");
    let spec = VdaSpec {
        more: Box::leak(more.into_boxed_str()),
        ..VdaSpec::new("VDA-01", (0.0, 0.0))
    };
    let robot = VdaRobot::new(&spec, &log);
    let leader = VdaRobot::new(&VdaSpec::new("VDA-02", (2.0 * apart, 0.0)), &log);
    let mut robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(robot.clone())];
    if led {
        robots.push(Arc::new(leader));
    }
    let mut bench = Bench::new(line_with_a_way_back(apart), robots, log);
    bench.start_fleet().await;
    let to = |order: &str, end: &str, serial: &str| {
        HostOrder::moving(order, end).pinned_to(Some(serial.to_owned()))
    };
    if led {
        bench.submit(to("O-2", "N11", "VDA-02"));
    }
    bench.submit(to("O-1", if led { "N8" } else { "N11" }, "VDA-01"));
    bench
        .until(PATIENCE, "the robot sets off", |_| robot.events().driving)
        .await;
    let set_off = clock::now();
    let (mut stands, mut stood, mut drove) = (0, Duration::ZERO, true);
    while !bench.is_completed("O-1") {
        if clock::since(set_off) >= PATIENCE {
            bench.fail("it does not arrive");
        }
        bench.tick().await;
        let now = robot.events();
        if !now.driving && !now.node_states.is_empty() {
            stands += u32::from(drove);
            stood += TICK;
        }
        drove = now.driving;
    }
    let least = Duration::from_secs_f64(interval_s);
    let got = robot.orders_got();
    for (one, next) in got.iter().zip(got.iter().skip(1)) {
        let apart = next.duration_since(*one);
        assert!(apart >= least, "two orders {apart:?} apart, not {least:?}");
    }
    Drove {
        took: clock::since(set_off),
        stands,
        stood,
    }
}

/// A robot is sent no two orders closer than its factsheet asks, alone or behind another,
/// and comes to the end of its way all the same.
#[tokio::test(start_paused = true)]
async fn the_least_order_interval_is_kept_and_the_way_driven_to_its_end() {
    for interval_s in [1.0, 3.0] {
        for led in [false, true] {
            down_the_line(interval_s, 5.0, led).await;
        }
    }
}

/// Measures what the interval costs a robot: a release that waits lets it stand at the end
/// of the one before.
#[tokio::test(start_paused = true)]
#[ignore = "a measurement, read from its output"]
async fn what_the_least_order_interval_costs_on_the_way() {
    for led in [false, true] {
        for apart in [2.0, 5.0, 10.0] {
            for interval_s in [0.0, 1.0, 3.0, 5.0, 10.0] {
                let drove = down_the_line(interval_s, apart, led).await;
                println!(
                    "led {led:5}  links {apart:4.1} m  interval {interval_s:4.1} s  drives {:5.1} s  stands {:2} times, {:4.1} s",
                    drove.took.as_secs_f64(),
                    drove.stands,
                    drove.stood.as_secs_f64()
                );
            }
        }
    }
}
