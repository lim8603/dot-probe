//! The scenes of the linked bench with our own robots.

use std::sync::Arc;
use std::time::Duration;

use probe_fleet_interface::CANCELLED;
use probe_host_interface::HostOrder;
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, STANDS_STILL, Site};
use crate::estop_latch::{LatchCause, Person, StopScope};
use crate::fleet_core::tests::{link, node, two_way};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart. Past what a robot rides through without
/// the alarm of its link.
const GONE: Duration = Duration::from_secs(5);

/// Nodes `N0` to `N8` in a line, 5 m apart, driven both ways.
fn line() -> Site {
    let name = |i: u32| format!("N{i}");
    Site {
        nodes: (0..9)
            .map(|i| node(&name(i), 5.0 * f64::from(i), 0.0))
            .collect(),
        links: (0..8)
            .flat_map(|i| two_way(&format!("L{i}"), &name(i), &name(i + 1)))
            .collect(),
        policy: "",
    }
}

/// A lane of one link, `E1` to `E2`, driven both ways, and a way round it by `O` and
/// `K`: `P` leads onto `E1`, `Q` onto `E2`, and `G` lies past both. `S` leads to `P`,
/// aside from all of it. No robot is moved out of the way.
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
            node("S", -8.0, 0.0),
        ],
        links: [
            two_way("E", "E1", "E2").to_vec(),
            vec![
                link("SP", "S", "P"),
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

fn spec(serial: &'static str, at: (f64, f64)) -> OurSpec {
    OurSpec {
        id: Uuid::new_v4(),
        serial,
        at,
        lag: Duration::from_millis(100),
        dials: Dials::BeforeThePort,
    }
}

fn stands_at(robot: &OurRobot, (x, y): (f64, f64)) -> bool {
    let at = robot.standing();
    (at.0 - x).hypot(at.1 - y) < 0.1
}

/// The fleet is cut off with one of our robots on the way to where a payload goes,
/// and started again: the robot, which drove on, does its work to the end, whether it
/// is back on the broker before the fleet listens or after.
#[tokio::test(start_paused = true)]
async fn our_robot_carries_a_payload_through_a_fleet_restart() {
    for dials in [
        Dials::BeforeThePort,
        Dials::After(Duration::from_millis(500)),
    ] {
        let log = Log::new();
        let spec = OurSpec {
            dials,
            ..spec("OUR-01", (0.0, 0.0))
        };
        let robot = OurRobot::new(&spec, &log);
        let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
        bench.start_fleet().await;
        bench
            .until(PATIENCE, "the fleet heard the robot", |_| {
                robot.heard().is_some()
            })
            .await;
        bench.submit(HostOrder::new("T-1", "N2", "N8", "box"));
        bench
            .until(PATIENCE, "the robot is under way with the payload", |_| {
                robot.says().completed_tasks.len() == 1 && robot.standing().0 > 17.0
            })
            .await;
        bench.cut_fleet();
        bench.pass(GONE).await;
        assert!(robot.standing().0 > 20.0, "it drove on");
        assert!(!bench.is_completed("T-1"));
        bench.start_fleet().await;
        bench
            .until(PATIENCE, "the order is done", |b| b.is_completed("T-1"))
            .await;
        assert!(stands_at(&robot, (40.0, 0.0)), "{:?}", robot.standing());
        let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
        assert!(alarms.is_empty(), "nothing is left standing: {alarms:?}");
    }
}

/// One of our robots drives on out of reach with a payload aboard, for less time than its
/// connection takes to notice or for more, the same fleet there all along or another
/// started meanwhile. In reach again, it is heard and does its work to the end.
#[tokio::test(start_paused = true)]
async fn our_robot_carries_a_payload_on_out_of_reach() {
    for (out_for, restarts) in [(5, false), (15, false), (5, true), (15, true)] {
        let log = Log::new();
        let robot = OurRobot::new(&spec("OUR-01", (0.0, 0.0)), &log);
        let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
        bench.start_fleet().await;
        bench.submit(HostOrder::new("T-1", "N2", "N8", "box"));
        bench
            .until(PATIENCE, "the robot is under way with the payload", |_| {
                robot.says().completed_tasks.len() == 1 && robot.standing().0 > 17.0
            })
            .await;
        robot.lose_reach();
        if restarts {
            bench.cut_fleet();
            bench.start_fleet().await;
        }
        bench.pass(Duration::from_secs(out_for)).await;
        assert!(robot.standing().0 > 21.0, "it drove on");
        let heard = robot.heard().expect("it was heard before");
        assert!(heard.x < 18.0, "and nobody heard so: {}", heard.x);
        robot.regain_reach();
        bench
            .until(PATIENCE, "the order is done", |b| b.is_completed("T-1"))
            .await;
        assert!(stands_at(&robot, (40.0, 0.0)), "{:?}", robot.standing());
        // The restart's window for work nobody claimed is over by then, and any wait of
        // the fleet's for an answer that was lost.
        bench.pass(Duration::from_mins(1)).await;
        let alarms: Vec<_> = bench.fleet().active_alarms().cloned().collect();
        assert!(alarms.is_empty(), "nothing is left standing: {alarms:?}");
    }
}

/// A robot with a payload is blocked short of the lane and called off its drive, to be
/// sent round. The fleet hears that it let the drive go, and is cut off before it sends
/// it out again: the robot has nothing left to say of that work. The next run still
/// gives the drive to the robot that carries the payload, not to one that stands idle.
#[tokio::test(start_paused = true)]
async fn a_payloads_drive_let_go_before_a_restart_goes_to_the_robot_that_carries_it() {
    let log = Log::new();
    let carries = OurRobot::new(&spec("OUR-A", (-4.0, 0.0)), &log);
    let in_the_way = OurRobot::new(&spec("OUR-B", (4.0, 4.0)), &log);
    let idle = OurRobot::new(&spec("OUR-C", (-8.0, 0.0)), &log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![
        Arc::new(carries.clone()),
        Arc::new(in_the_way.clone()),
        Arc::new(idle.clone()),
    ];
    let mut bench = Bench::new(lane_with_a_way_round(), robots, log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("B-1", "E2").pinned_to(Some("OUR-B".to_owned())));
    bench
        .until(PATIENCE, "the first robot has its order", |_| {
            !in_the_way.says().executing_task.is_empty()
        })
        .await;
    // An order that names its robot is bound to it again after a restart whatever the
    // ledger keeps of the binding, so this one names none.
    bench.submit(HostOrder::new("A-1", "P", "G", "box"));
    bench
        .until(PATIENCE, "the robot at the payload took it up", |_| {
            carries.says().completed_tasks.len() == 1
        })
        .await;

    bench
        .until(PATIENCE, "the fleet heard the drive let go", |_| {
            carries.heard().is_some_and(|heard| {
                heard
                    .last_failure
                    .is_some_and(|failed| failed.error == CANCELLED)
            })
        })
        .await;
    assert!(
        carries.says().executing_task.is_empty() && carries.says().completed_tasks.is_empty(),
        "it has nothing left to say of the work"
    );
    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "the payload is where it goes", |b| {
            b.is_completed("A-1")
        })
        .await;
    assert!(stands_at(&carries, (8.0, 0.0)), "{:?}", carries.standing());
    assert!(stands_at(&idle, (-8.0, 0.0)), "{:?}", idle.standing());
}

/// The fleet and its robot lose their power together, the robot midway along a link,
/// and both come back. The robot knows its mission and not the drive it was on: the
/// drive goes out again, is held or fails, and does not stand as sent for good.
#[tokio::test(start_paused = true)]
async fn a_drive_a_power_cut_took_from_fleet_and_robot_does_not_stand_for_good() {
    let log = Log::new();
    let robot = OurRobot::new(&spec("OUR-01", (0.0, 0.0)), &log);
    let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::moving("O-1", "N8"));
    bench
        .until(PATIENCE, "the robot is midway along a link", |_| {
            robot.standing().0 > 12.0
        })
        .await;
    bench.cut_fleet();
    robot.power_cut();
    bench.pass(GONE).await;
    robot.power_on();
    let back = robot.says();
    assert!(
        back.executing_task.is_empty() && !back.executing_mission.is_empty(),
        "it knows its mission and not its drive: {back:?}"
    );
    bench.may_give_up = true;
    bench.start_fleet().await;
    bench
        .until(STANDS_STILL, "the drive is settled", |b| {
            let told = b.orders["O-1"].as_ref();
            told.is_some_and(|told| told.state.is_final())
                || !robot.says().executing_task.is_empty()
                || !b
                    .run
                    .as_ref()
                    .expect("a run")
                    .fleet
                    .held_missions()
                    .is_empty()
        })
        .await;
}

/// A person has a robot stopped on its way: the other robot does its work, and the upstream
/// hears of no failure. Let go on, the first does its next work.
#[tokio::test(start_paused = true)]
async fn a_robot_stopped_on_its_way_leaves_its_work_to_another() {
    let log = Log::new();
    let first = OurRobot::new(&spec("OUR-01", (-20.0, 0.0)), &log);
    let other = OurRobot::new(&spec("OUR-02", (40.0, 10.0)), &log);
    let robots: Vec<Arc<dyn BenchRobot>> = vec![Arc::new(first.clone()), Arc::new(other.clone())];
    let way = |a, b| two_way(&format!("{a}{b}"), a, b);
    let fork = Site {
        nodes: vec![
            node("A", -20.0, 0.0),
            node("C", 0.0, 0.0),
            node("B", 40.0, 10.0),
            node("G", 0.0, 10.0),
            node("D", 0.0, 20.0),
        ],
        links: [way("A", "C"), way("B", "G"), way("C", "G"), way("G", "D")].concat(),
        policy: "",
    };
    let mut bench = Bench::new(fork, robots, log);
    bench.knows(&first);
    bench.knows(&other);
    bench.start_fleet().await;
    bench.pass(GONE).await;
    bench.submit(HostOrder::moving("O-1", "G"));
    bench
        .until(PATIENCE, "the nearer robot is on its way", |_| {
            first.standing().0 > -17.0
        })
        .await;
    let latch = bench.fleet().estop_latch();
    let by = Person {
        sub: "operator".to_owned(),
        role: "Administrator".to_owned(),
    };
    let scope = StopScope::Robot(first.id());
    latch.stop(scope, LatchCause::RobotStoppedByPerson, by.clone().into());
    bench
        .until(PATIENCE, "the work is done", |b| b.is_completed("O-1"))
        .await;
    assert!(other.standing().0.abs() < 0.3, "by the other");
    assert!(first.standing().0 < -10.0, "{:?}", first.standing());
    latch.release(None, by.clone()).expect("a stop in force");
    bench.pass(GONE).await;
    latch.resume(by).expect("every stop released");
    bench.submit(HostOrder::moving("O-2", "A").pinned_to(Some("OUR-01".to_owned())));
    bench
        .until(PATIENCE, "the first goes on", |b| b.is_completed("O-2"))
        .await;
}

/// A robot under way with a payload loses its power with the fleet, and does not come
/// back when the fleet does. Once the fleet has waited for it, the work is held for a
/// person: failed, nobody would know a payload stands on that robot.
#[tokio::test(start_paused = true)]
async fn the_payload_of_a_robot_that_does_not_come_back_is_held_for_a_person() {
    let log = Log::new();
    let robot = OurRobot::new(&spec("OUR-01", (0.0, 0.0)), &log);
    let mut bench = Bench::new(line(), vec![Arc::new(robot.clone())], log);
    bench.may_give_up = true;
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "N2", "N8", "box"));
    bench
        .until(PATIENCE, "the robot is under way with the payload", |_| {
            robot.says().completed_tasks.len() == 1 && robot.standing().0 > 17.0
        })
        .await;
    bench.cut_fleet();
    robot.power_cut();
    bench.pass(GONE).await;
    bench.start_fleet().await;
    bench
        .until(PATIENCE, "the work is held", |b| {
            let run = b.run.as_ref().expect("a fleet runs");
            run.fleet
                .held_missions()
                .iter()
                .any(|held| held.external_id == "T-1" && held.robot_id == robot.id().to_string())
        })
        .await;
}
