//! The scenes of an order taken away from a robot that may go on with it: the order ends
//! by what the robot says became of the work, however long that takes and whatever fleet
//! hears it.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostEndReason, HostOrder, HostOrderState, HostPayloadLocation};
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::scenes::{crossing, line_with_a_spur};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, Log, PAST_THE_WINDOW, SOLUTION};
use crate::drive_settings::{Catalog, CatalogPayload};

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(4);
/// How long the fleet is gone at a restart.
const GONE: Duration = Duration::from_secs(2);
/// Where the payload of `T-1` is taken up, along the way, m.
const PICKUP: f64 = 10.0;

fn ours(log: &Arc<Log>) -> OurRobot {
    let spec = OurSpec {
        id: Uuid::new_v4(),
        serial: "OUR-01",
        at: (-20.0, 0.0),
        lag: Duration::from_millis(100),
        dials: Dials::BeforeThePort,
    };
    OurRobot::new(&spec, log)
}

fn of_a_maker(log: &Arc<Log>) -> VdaRobot {
    VdaRobot::new(&VdaSpec::new("VDA-01", (-20.0, 0.0)), log)
}

/// One robot, on its way to the payload of the transport `T-1`, with most of it to go.
async fn on_the_way(robot: &Arc<dyn BenchRobot>, log: Arc<Log>) -> Bench {
    let mut bench = Bench::new(crossing(), vec![Arc::clone(robot)], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "M", "K", "pallet"));
    bench
        .until(PATIENCE, "it is on its way", |_| robot.standing().0 > -15.0)
        .await;
    bench
}

async fn restart(bench: &mut Bench) {
    bench.cut_fleet();
    bench.pass(GONE).await;
    bench.start_fleet().await;
}

/// The mission of `T-1`.
fn mission(bench: &Bench) -> Uuid {
    let told = bench.orders["T-1"].as_ref().expect("it was taken in");
    told.mission_ids[0]
}

fn assert_waits(bench: &Bench) {
    assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
    assert!(bench.held().is_empty(), "nothing says what the robot did");
}

/// Its upstream withdraws an order, or a person cancels it, while its robot is out of reach
/// on the way to the payload. The robot knows nothing of it and drives on to where people
/// put the payload on it. The upstream never hears that the payload is where it was: the
/// order stays open, over a restart of the fleet too, and is held for a person once the
/// robot is heard.
#[tokio::test(start_paused = true)]
async fn an_order_taken_away_unheard_is_held_where_its_robot_came_to_the_payload() {
    for (by_person, restarts, is_ours) in [
        (false, false, false),
        (false, false, true),
        (false, true, false),
        (false, true, true),
        (true, false, false),
        (true, true, true),
    ] {
        let log = Log::new();
        let robot: Arc<dyn BenchRobot> = if is_ours {
            Arc::new(ours(&log))
        } else {
            Arc::new(of_a_maker(&log))
        };
        let mut bench = on_the_way(&robot, log).await;
        robot.lose_reach();
        bench.pass(Duration::from_secs(1)).await;
        if by_person {
            // A person gave the work up, not the upstream.
            bench.may_give_up = true;
            let work = mission(&bench);
            let taken = bench.fleet().cancel_mission(work).await;
            taken.expect("it runs");
        } else {
            bench.withdraw("T-1");
        }
        bench.tick().await;
        if restarts {
            restart(&mut bench).await;
        }
        bench
            .until(PATIENCE, "it stands at the payload", |_| {
                (robot.standing().0 - PICKUP).abs() < 0.3
            })
            .await;
        bench.pass(PAST_THE_WINDOW).await;
        assert_waits(&bench);
        robot.regain_reach();
        bench
            .until(PATIENCE, "a person is to see to it", |b| {
                !b.held().is_empty()
            })
            .await;
        assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
    }
}

/// The same, with the robot heard again short of the payload. It is told to stop, does, and
/// the order ends with the payload where it was.
#[tokio::test(start_paused = true)]
async fn an_order_taken_away_unheard_ends_once_its_robot_stopped_short_of_the_payload() {
    for (restarts, is_ours) in [(false, false), (false, true), (true, false), (true, true)] {
        let log = Log::new();
        let robot: Arc<dyn BenchRobot> = if is_ours {
            Arc::new(ours(&log))
        } else {
            Arc::new(of_a_maker(&log))
        };
        let mut bench = on_the_way(&robot, log).await;
        robot.lose_reach();
        bench.pass(Duration::from_secs(1)).await;
        bench.withdraw("T-1");
        bench.tick().await;
        if restarts {
            restart(&mut bench).await;
        }
        bench.pass(Duration::from_secs(2)).await;
        assert_waits(&bench);
        robot.regain_reach();
        bench
            .until(PATIENCE, "it is withdrawn", |b| {
                b.state_of("T-1") == Some(HostOrderState::Cancelled)
            })
            .await;
        assert!(robot.standing().0 < PICKUP - 1.0, "short of the payload");
        let told = bench.orders["T-1"].as_ref().expect("the end");
        let at_the_pickup = HostPayloadLocation::Origin {
            target: Some("M".to_owned()),
        };
        assert_eq!(told.payload_location, Some(at_the_pickup));
    }
}

/// The robot of a withdrawn order never comes back, and people take it off the roster. The
/// order ends then, and the upstream hears that nobody knows where the payload is.
#[tokio::test(start_paused = true)]
async fn an_order_taken_away_ends_once_its_robot_is_off_the_roster() {
    for restarts in [false, true] {
        let log = Log::new();
        let first = ours(&log);
        let robot: Arc<dyn BenchRobot> = Arc::new(first.clone());
        let mut bench = on_the_way(&robot, log).await;
        first.power_cut();
        bench.pass(Duration::from_secs(1)).await;
        bench.withdraw("T-1");
        bench.tick().await;
        if restarts {
            restart(&mut bench).await;
        }
        bench.pass(PAST_THE_WINDOW).await;
        assert_waits(&bench);
        let id = robot.id().to_string();
        let mut alarms = bench.fleet().active_alarms();
        assert!(
            alarms.any(|a| a.code.as_str() == "robot_comms_lost" && a.source == id),
            "a person is told whom it waits for"
        );
        drop(alarms);
        bench.fleet().apply_robot_roster(SOLUTION, Vec::new(), None);
        bench
            .until(PATIENCE, "the order ends", |b| {
                b.state_of("T-1") == Some(HostOrderState::Cancelled)
            })
            .await;
        let told = bench.orders["T-1"].as_ref().expect("the end");
        assert_eq!(told.end_reason, Some(HostEndReason::UpstreamCancel));
        assert_eq!(told.payload_location, Some(HostPayloadLocation::Unknown));
    }
}

/// A robot says that it took the cancel and drives on with the work. Taking it is no word
/// that it stopped: a person is called, the robot is told again all the while, and the
/// order is not said to be over.
#[tokio::test(start_paused = true)]
async fn a_robot_that_takes_the_cancel_and_drives_on_is_named() {
    let log = Log::new();
    let first = ours(&log);
    let robot: Arc<dyn BenchRobot> = Arc::new(first.clone());
    let mut bench = on_the_way(&robot, log).await;
    first.drives_on_when_cancelled();
    bench.withdraw("T-1");
    bench
        .until(Duration::from_secs(10), "a person is called", |b| {
            let run = b.run.as_ref().expect("a fleet runs");
            let mut alarms = run.fleet.active_alarms();
            alarms.any(|a| {
                a.code.as_str() == "robot_task_mismatch"
                    && a.source == robot.id().to_string()
                    && a.params.get("variant").is_some_and(|v| v == "ended_kept")
            })
        })
        .await;
    assert_waits(&bench);
    let told = first.cancels_taken();
    bench.pass(Duration::from_secs(5)).await;
    assert!(first.cancels_taken() >= told + 4, "it is told again");
    assert_waits(&bench);
    bench
        .until(PATIENCE, "it came to the payload all the same", |b| {
            !b.held().is_empty()
        })
        .await;
}

/// An order passes its payload's exposure limit while its robot is out of reach on the way to
/// the payload, and the upstream withdraws it after that. The robot came to the payload, so
/// the order is held for a person; a restart does not take the withdrawal for one not carried
/// out yet, which would end the hold with nobody having seen to the payload.
#[tokio::test(start_paused = true)]
async fn a_withdrawal_carried_out_with_an_overdue_order_does_not_end_its_hold_after_a_restart() {
    let log = Log::new();
    let robot: Arc<dyn BenchRobot> = Arc::new(of_a_maker(&log));
    let mut bench = Bench::new(crossing(), vec![Arc::clone(&robot)], log);
    // The limit gives the work up, not the upstream.
    bench.may_give_up = true;
    bench.knows(&*robot);
    bench.start_fleet().await;
    let kept_short = CatalogPayload {
        max_exposure_secs: Some(15),
        ..CatalogPayload::default()
    };
    let catalog = Catalog::from([("pallet".to_owned(), kept_short)]);
    bench.fleet().set_payload_catalog(SOLUTION, catalog);
    bench.submit(HostOrder::new("T-1", "M", "K", "pallet"));
    bench
        .until(PATIENCE, "it is on its way", |_| robot.standing().0 > -15.0)
        .await;
    robot.lose_reach();
    bench
        .until(PATIENCE, "it is overdue", |b| {
            let run = b.run.as_ref().expect("a fleet runs");
            let mut alarms = run.fleet.active_alarms();
            alarms.any(|a| a.code.as_str() == "order_deadline_exceeded")
        })
        .await;
    assert_waits(&bench);
    bench.withdraw("T-1");
    bench
        .until(PATIENCE, "it stands at the payload", |_| {
            (robot.standing().0 - PICKUP).abs() < 0.3
        })
        .await;
    bench.pass(Duration::from_secs(5)).await;
    assert_waits(&bench);
    robot.regain_reach();
    bench
        .until(PATIENCE, "a person is to see to it", |b| {
            !b.held().is_empty()
        })
        .await;
    restart(&mut bench).await;
    bench.pass(PAST_THE_WINDOW).await;
    assert_eq!(bench.held().len(), 1);
    assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
}

/// People took a robot off the floor and the roster while the fleet was down, with work on it
/// that the upstream withdraws only once the next fleet serves. Nothing will be heard of that
/// robot, and the order ends all the same.
#[tokio::test(start_paused = true)]
async fn an_order_withdrawn_late_ends_whose_robot_left_while_the_fleet_was_down() {
    let log = Log::new();
    let robot: Arc<dyn BenchRobot> = Arc::new(of_a_maker(&log));
    let mut bench = on_the_way(&robot, log).await;
    bench.cut_fleet();
    // Its work alone says that the fleet has to do with it.
    bench.ledger.forget(robot.id(), "unheard_way");
    bench.robots.clear();
    bench.may_give_up = true;
    bench.start_fleet().await;
    bench.pass(Duration::from_secs(2)).await;
    bench.withdraw("T-1");
    let ended = |b: &Bench| b.state_of("T-1") == Some(HostOrderState::Cancelled);
    bench.until(Duration::from_secs(10), "it ends", ended).await;
}

/// Where people bring a robot that broke down, off every way, m.
const CARRIED_OFF: (f64, f64) = (3.0, -20.0);

/// A robot on its way with the payload of `T-1` from `M` to `D`, and another that is to go
/// where it does.
async fn loaded_and_another(is_ours: bool) -> (Bench, Arc<dyn BenchRobot>, VdaRobot) {
    let log = Log::new();
    let first: Arc<dyn BenchRobot> = if is_ours {
        let spec = OurSpec {
            id: Uuid::new_v4(),
            serial: "OUR-01",
            at: (-5.0, 0.0),
            lag: Duration::from_millis(100),
            dials: Dials::BeforeThePort,
        };
        Arc::new(OurRobot::new(&spec, &log))
    } else {
        Arc::new(VdaRobot::new(&VdaSpec::new("VDA-01", (-5.0, 0.0)), &log))
    };
    let other = VdaRobot::new(&VdaSpec::new("VDA-02", (10.0, 5.0)), &log);
    let robots = vec![Arc::clone(&first), Arc::new(other.clone())];
    let mut bench = Bench::new(line_with_a_spur(), robots, log);
    bench.start_fleet().await;
    let serial = first.declaration().serial_number;
    bench.submit(HostOrder::new("T-1", "M", "D", "pallet").pinned_to(Some(serial)));
    bench
        .until(PATIENCE, "the payload is on its way", |_| {
            first.standing().0 > 2.0
        })
        .await;
    (bench, first, other)
}

/// A robot broke down with its payload aboard. Its order waits for it, and keeps others off
/// its way, for as long as it is on the roster. Once people have taken it off that, a person
/// is to see to the payload, and the others get by: with the fleet it was lost to, and with
/// one started since.
#[tokio::test(start_paused = true)]
async fn a_loaded_order_is_for_a_person_once_its_robot_is_off_the_roster() {
    for is_ours in [false, true] {
        for restarts in [false, true] {
            let (mut bench, first, other) = loaded_and_another(is_ours).await;
            first.is_driven_by_hand(true);
            bench.pass(Duration::from_secs(2)).await;
            first.lose_reach();
            first.is_driven_to(CARRIED_OFF);
            bench.submit(HostOrder::moving("O-2", "D").pinned_to(Some("VDA-02".to_owned())));
            bench.pass(PAST_THE_WINDOW).await;
            assert!(!bench.is_completed("O-2"), "it is kept off the way");
            assert!(bench.held().is_empty(), "the robot may come back");
            bench.may_give_up = true;
            bench.log.note("--- the first is taken off the roster");
            bench.yet_to_join.insert(first.id());
            bench.name_robots();
            if restarts {
                restart(&mut bench).await;
                bench.pass(PAST_THE_WINDOW).await;
            }
            bench
                .until(Duration::from_secs(10), "a person is to see to it", |b| {
                    !b.held().is_empty()
                })
                .await;
            assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
            bench
                .until(PATIENCE, "the other gets by", |b| b.is_completed("O-2"))
                .await;
            assert!((other.standing().0 - 20.0).abs() < 0.3);
            // Where it stood, short of X, is free as well.
            bench.submit(HostOrder::moving("O-3", "P").pinned_to(Some("VDA-02".to_owned())));
            bench
                .until(PATIENCE, "the other gets past", |b| b.is_completed("O-3"))
                .await;
            assert_eq!(first.standing(), CARRIED_OFF);
            let held = bench.held();
            assert_eq!(held.len(), 1);
            bench.settle_held(&held[0]);
            bench
                .until(PATIENCE, "the order ends", |b| {
                    b.state_of("T-1").is_some_and(HostOrderState::is_final)
                })
                .await;
        }
    }
}

/// Off the roster and out of reach, a robot goes on to where its payload goes. Back on the
/// roster and heard, it does nothing of its own until a person has the order go on, which ends
/// where it was to.
#[tokio::test(start_paused = true)]
async fn a_loaded_order_goes_on_by_a_person_once_its_robot_is_back() {
    for is_ours in [false, true] {
        let (mut bench, first, _) = loaded_and_another(is_ours).await;
        bench.may_give_up = true;
        // Its way was let go with it: nothing says that it drove where it is by then.
        bench.may_accuse = true;
        first.lose_reach();
        bench.pass(Duration::from_secs(10)).await;
        bench.yet_to_join.insert(first.id());
        bench.name_robots();
        bench
            .until(Duration::from_secs(10), "a person is to see to it", |b| {
                !b.held().is_empty()
            })
            .await;
        bench.pass(Duration::from_secs(20)).await;
        bench.yet_to_join.clear();
        bench.name_robots();
        first.regain_reach();
        bench.pass(PAST_THE_WINDOW).await;
        let held = bench.held();
        assert_eq!(held.len(), 1, "it waits for a person");
        assert!(held[0].can_resume && held[0].resumable, "{held:?}");
        assert_eq!(bench.state_of("T-1"), Some(HostOrderState::Processing));
        let mission = held[0].mission_id.parse().expect("a mission's id");
        let went_on = bench.fleet().resume_held(mission, None).await;
        went_on.expect("it is held");
        bench
            .until(PATIENCE, "it is done", |b| b.is_completed("T-1"))
            .await;
        assert!((first.standing().0 - 20.0).abs() < 0.3);
    }
}
