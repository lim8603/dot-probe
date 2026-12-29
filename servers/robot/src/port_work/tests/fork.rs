//! A robot that works ports with the fork on its lift, through a dock the layout
//! draws: the lift's heights against the port's load surface, the wait for the
//! lift at the entry node, a lift short of its height, and the refusals before
//! anything moves. Last, the fork at a rack that trades no signals, checking the
//! upstream with the robot's own payload sensors.

use std::sync::atomic::Ordering;

use probe_fleet_interface::equipment::{
    ContactOffset, EquipmentStep, HandshakeCause, TransferDirection, TransferPhase,
};
use probe_robot::RobotModeState;
use probe_world::protocol::{PinnedProtocol, TakenOver};

use super::super::{DockingModel, Fork, NO_OFFSET, OUT_OF_REACH, PortWork, SENSE_WAIT_MS};
use super::{
    CONTACT, CYCLE_MS, DOCK, GIVE_UP_MS, PortSpec, SimLift, SimRobot, drawn_dock, port,
    seeded_bodies, step,
};

/// The port's load surface above the floor at its contact node, in mm.
const SURFACE_MM: i32 = 1_200;
pub(super) const FORK: Fork = Fork {
    lowered_mm: 100,
    raised_mm: 1_600,
    under_mm: 30,
    over_mm: 50,
    tolerance_mm: 4,
    leave_within_mm: None,
    wait_ms: 2_000,
};
/// The lift height a pick comes in at and a drop sets down to.
pub(super) const UNDER: i32 = SURFACE_MM - 30 - 100;
/// The lift height a drop comes in at and a pick lifts to.
pub(super) const OVER: i32 = SURFACE_MM + 50 - 100;

/// A robot with `fork` on a lift that moves `rate_mm` a cycle, at the entry node of
/// [`drawn_dock`].
pub(super) fn forked(spec: &super::PortSpec, loaded: bool, fork: Fork, rate_mm: i32) -> SimRobot {
    let mut robot = SimRobot::new(spec, loaded);
    robot.model = DockingModel {
        fork: Some(fork),
        ..DockingModel::default()
    };
    robot.lift = Some(SimLift {
        mm: 0,
        target: 0,
        rate_mm,
        stalls_at: None,
        transfer: false,
    });
    robot
}

pub(super) fn fork_step(spec: &super::PortSpec, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        contact_offset: Some(ContactOffset {
            x_mm: 0,
            y_mm: 0,
            z_mm: SURFACE_MM,
        }),
        ..step(spec, direction, 0)
    }
}

#[test]
fn a_pick_comes_in_under_the_load_surface_and_lifts_the_payload_over_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(&spec, false, FORK, 2_000);

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    assert_eq!(result, Ok(()));
    assert!(!faulted);
    assert_eq!(robot.lift_orders, [UNDER, OVER]);
    assert!(robot.loaded);
    assert!(!robot.material.load(Ordering::Acquire));
    assert_eq!(robot.pose, CONTACT, "back on the entry node");
    assert!(
        robot.held_at.is_empty(),
        "a lift that keeps up holds nothing"
    );
    assert!(!robot.lift_short);
}

/// A fork left in the dock drives out only with its lift known to stand at a height it
/// drives there with.
#[test]
fn a_fork_left_in_the_dock_stays_with_its_lift_between_or_unread() {
    use crate::port_work::{AboutToLeave, StaysInDock};
    use probe_fleet_interface::types::LoadAboard;
    use probe_runtime::control_runtime::RuntimeMode;

    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.pose.x = DOCK.0;
    let left = robot
        .begin(&fork_step(&spec, TransferDirection::Receive), 0)
        .left_in_dock()
        .expect("in the dock");
    let material = left.plan.to_lines(left.plan.roles.material);
    let stays = |lift_mm: Option<i32>| {
        left.stays(&AboutToLeave {
            device: Some(RuntimeMode::Holding),
            lift_mm,
            own_load: Some(false),
            pio: probe_runtime::pio_binding::PioHeard {
                sample: Some(probe_device::PioSample {
                    inputs: material,
                    link: probe_device::PioLink::Connected,
                }),
                ..Default::default()
            },
            told: LoadAboard::Empty,
        })
    };
    assert_eq!(stays(Some(UNDER)), None);
    assert_eq!(stays(Some(OVER)), None);
    let astray = [i32::midpoint(UNDER, OVER), OVER + 100, 500];
    for lift_mm in astray.map(Some).into_iter().chain([None]) {
        assert_eq!(
            stays(lift_mm),
            Some(StaysInDock::LiftBetween),
            "{lift_mm:?}"
        );
    }
}

/// A payload a person took aboard by hand counts only with the lift where a pick leaves
/// it: a fork left lower would drive out with the payload against the load surface.
#[test]
fn a_payload_picked_by_hand_needs_the_lift_at_its_height() {
    let [mut transfer, _, _] = seeded_bodies();
    transfer.taken_over = TakenOver::Wait;
    let spec = port(transfer, true);
    for (left_at, goes_on) in [(OVER, true), (OVER - 20, false)] {
        let mut robot = forked(&spec, false, FORK, 10);
        let lift = robot.lift.as_mut().unwrap();
        (lift.mm, lift.target) = (UNDER, UNDER);
        let mut work = robot.begin(&fork_step(&spec, TransferDirection::Receive), 0);
        let (mut faulted, mut turned, mut now) = (false, None, 0);
        let result = loop {
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            let lift = robot.lift.as_mut().unwrap();
            match turned {
                None if lift.transfer && lift.mm > UNDER => {
                    turned = Some(now);
                    robot.duty.mode = RobotModeState::Manual;
                }
                Some(at) if now == at + 30_000 => {
                    (lift.mm, lift.target) = (left_at, left_at);
                    robot.loaded = true;
                    robot.material.store(false, Ordering::Release);
                    robot.duty.mode = RobotModeState::Automatic;
                }
                _ => {}
            }
            now += CYCLE_MS;
            assert!(now < 3 * GIVE_UP_MS, "the handshake did not end");
        };
        assert!(turned.is_some());
        if goes_on {
            assert_eq!(result, Ok(()));
            assert_eq!(robot.pose, CONTACT, "out with it");
        } else {
            assert_eq!(result.unwrap_err().phase, TransferPhase::During);
            assert!((robot.pose.x - DOCK.0).abs() < 1e-9, "it stays docked");
        }
    }
}

#[test]
fn a_drop_comes_in_over_the_load_surface_and_sets_the_payload_down_under_it() {
    let [_, _, both] = seeded_bodies();
    let spec = port(both, false);
    let mut robot = forked(&spec, true, FORK, 2_000);

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Deliver));

    assert_eq!(result, Ok(()));
    assert_eq!(robot.lift_orders, [OVER, UNDER]);
    assert!(!robot.loaded);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn a_lift_short_of_its_height_near_the_contact_node_stops_the_robot_there_under_its_alarm() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    // The way in takes 15 cycles, the lift some 27.
    let mut robot = forked(&spec, false, FORK, 40);
    robot.glides = true;
    robot.path_cycles = 15;

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight));
    assert!(robot.lift_short, "the alarm is raised");
    assert!(!faulted, "nothing moved the payload");
    assert!(robot.held_at.is_empty(), "no wait on the way in");
    assert!(
        robot.cancelled_at_end,
        "the path stops where the robot stands"
    );
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
    let off = (DOCK.0 - robot.pose.x).hypot(robot.pose.y);
    assert!(
        off > 0.0 && off <= 0.2 + 1e-9,
        "stopped within the contact node's arrival radius, short of it: {:?}",
        robot.pose
    );
}

#[test]
fn the_robot_leaves_the_entry_node_only_with_the_lift_as_close_as_the_model_says() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(
        &spec,
        false,
        Fork {
            leave_within_mm: Some(0),
            ..FORK
        },
        100,
    );
    robot.glides = true;
    robot.path_cycles = 15;

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    assert_eq!(result, Ok(()));
    assert!(!robot.held_at.is_empty(), "held for the lift");
    assert!(
        robot.held_at.iter().all(|at| *at == CONTACT),
        "held on the entry node only: {:?}",
        robot.held_at
    );
}

#[test]
fn a_lift_not_close_enough_by_the_end_of_the_wait_stops_the_robot_at_the_entry_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(
        &spec,
        false,
        Fork {
            leave_within_mm: Some(0),
            ..FORK
        },
        40,
    );
    robot.lift.as_mut().unwrap().stalls_at = Some(500);

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight));
    assert!(robot.lift_short, "the alarm is raised");
    assert!(!faulted);
    assert!(
        robot.ended_ms >= FORK.wait_ms,
        "the wait is the procedure's: {} ms",
        robot.ended_ms
    );
    assert!(robot.held_at.iter().all(|at| *at == CONTACT));
    assert_eq!(robot.pose, CONTACT, "never left the entry node");
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
    assert!(!robot.work_held, "the hold went with the drive in");
    let lift = robot.lift.unwrap();
    assert_eq!(lift.target, lift.mm, "the lift stopped where it stood");
}

#[test]
fn a_drive_in_that_ends_before_the_lift_is_there_stops_the_robot_on_the_dock() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    // The way in lands in 3 cycles, the lift takes some 27.
    let mut robot = forked(&spec, false, FORK, 40);

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight));
    assert!(robot.lift_short, "the alarm is raised");
    assert!(
        (robot.pose.x - DOCK.0).abs() < 1e-9,
        "on the dock: {:?}",
        robot.pose
    );
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
    assert_eq!(robot.lift_orders, [UNDER], "no transfer");
    let lift = robot.lift.unwrap();
    assert!(
        lift.target == lift.mm && lift.mm < UNDER,
        "the lift stopped short where it stood: {lift:?}"
    );
}

#[test]
fn a_port_without_its_offset_or_too_low_for_the_fork_is_refused_before_anything_moves() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let model = DockingModel {
        fork: Some(FORK),
        ..DockingModel::default()
    };
    let start =
        |step: &EquipmentStep| PortWork::start(step, CONTACT, &drawn_dock(), &model, 0).map(|_| ());

    let unmeasured = step(&spec, TransferDirection::Receive, 0);
    assert_eq!(start(&unmeasured), Err(NO_OFFSET.to_owned()));

    let mut low = fork_step(&spec, TransferDirection::Receive);
    low.contact_offset.as_mut().unwrap().z_mm = 100;
    assert_eq!(start(&low), Err(OUT_OF_REACH.to_owned()));
    low.contact_offset.as_mut().unwrap().z_mm = 130;
    assert_eq!(start(&low), Ok(()), "comes in at the lift's down end-stop");
    low.contact_offset.as_mut().unwrap().z_mm = 1_551;
    assert_eq!(
        start(&low),
        Err(OUT_OF_REACH.to_owned()),
        "cannot lift it over"
    );
    low.contact_offset.as_mut().unwrap().z_mm = 1_550;
    assert_eq!(start(&low), Ok(()), "lifts it to the up end-stop");
}

/// A person turning the switch on the way in stops the lift with the robot. Back on
/// automatic the lift goes to its height from wherever people left it, and the robot
/// drives on only once it is there: near the contact node a lift still short would end
/// the work.
#[test]
fn a_person_turning_the_switch_on_the_way_in_stops_the_lift_until_automatic() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let at_once = FORK;
    let waits = Fork {
        leave_within_mm: Some(0),
        ..FORK
    };
    for (fork, by_hand, device_lag_ms) in [
        (at_once, None, 0),
        (at_once, Some(0), 3 * CYCLE_MS),
        (waits, Some(700), 0),
    ] {
        let told = format!(
            "leaves within {:?}, by hand {by_hand:?}",
            fork.leave_within_mm
        );
        let mut robot = forked(&spec, false, fork, 100);
        robot.glides = true;
        robot.path_cycles = 15;
        robot.device_lag_ms = device_lag_ms;
        let mut work = robot.begin(&fork_step(&spec, TransferDirection::Receive), 0);
        let mut faulted = false;
        let mut now = 0;
        let mut turned = None;
        let mut stood = None;
        let result = loop {
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            let lift = robot.lift.unwrap();
            match turned {
                None if robot.path.is_some() && lift.mm >= 500 => {
                    turned = Some(now);
                    robot.duty.mode = RobotModeState::Manual;
                }
                // The cycle that sees the switch tells the lift, which stands once it has
                // taken that up.
                Some(at) if now <= at + CYCLE_MS + device_lag_ms => {
                    stood = Some((lift.mm, robot.pose));
                }
                Some(at) if now < at + 60_000 => {
                    assert!(robot.work_held, "{told}: held ahead of automatic");
                    assert_eq!(Some((lift.mm, robot.pose)), stood, "{told}: both stand");
                }
                Some(at) if now == at + 60_000 => {
                    if let Some(mm) = by_hand {
                        let lift = robot.lift.as_mut().unwrap();
                        (lift.mm, lift.target) = (mm, mm);
                    }
                    robot.duty.mode = RobotModeState::Automatic;
                }
                Some(at) if now > at && lift.mm < UNDER && !robot.loaded => {
                    assert_eq!(robot.pose, stood.unwrap().1, "{told}: the robot waits");
                }
                _ => {}
            }
            now += CYCLE_MS;
            assert!(now < GIVE_UP_MS, "{told}: the handshake did not end");
        };

        assert_eq!(result, Ok(()), "{told}");
        assert!(turned.is_some() && robot.loaded, "{told}");
        assert_eq!(robot.lift_orders, [UNDER, UNDER, OVER], "{told}");
        assert!(robot.stage_timeouts.is_empty(), "{told}");
    }
}

// ── At a rack that trades no signals ───────────────────────────────────

/// A rack keeping the standard transfer without signals, holding a payload or not.
pub(super) fn rack(material: bool) -> PortSpec {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    let body =
        probe_world::protocol::seeded_body(SEED, "Probe standard signal-less transfer").unwrap();
    PortSpec {
        id: "A1".into(),
        protocol: PinnedProtocol::new("p-1".into(), 1, "NONE".into(), false, body),
        comm_id: None,
        material,
    }
}

#[test]
fn a_pick_and_a_drop_at_a_rack_run_on_the_robots_own_sensors() {
    for (direction, material, loaded, orders) in [
        (TransferDirection::Receive, true, false, [UNDER, OVER]),
        (TransferDirection::Deliver, false, true, [OVER, UNDER]),
    ] {
        let spec = rack(material);
        let mut robot = forked(&spec, loaded, FORK, 2_000);
        robot.scans = true;
        robot.seats = true;

        let (result, faulted) = robot.run(&fork_step(&spec, direction));

        assert_eq!(result, Ok(()), "{direction:?}");
        assert!(!faulted, "{direction:?}: no link to lose");
        assert_eq!(robot.lift_orders, orders, "{direction:?}");
        assert_eq!(robot.loaded, !loaded, "{direction:?}");
        assert_eq!(robot.material.load(Ordering::Acquire), !material);
        assert_eq!(robot.pose, CONTACT, "{direction:?}: back on the entry node");
        assert!(!robot.load_mismatch);
    }
}

#[test]
fn a_payload_missing_or_a_place_taken_seen_from_the_entry_node_moves_nothing() {
    for (direction, material, loaded, cause) in [
        (
            TransferDirection::Receive,
            false,
            false,
            HandshakeCause::PayloadAbsent,
        ),
        (
            TransferDirection::Deliver,
            true,
            true,
            HandshakeCause::PlaceOccupied,
        ),
    ] {
        let spec = rack(material);
        let mut robot = forked(&spec, loaded, FORK, 2_000);
        robot.scans = true;
        robot.seats = true;

        let (result, faulted) = robot.run(&fork_step(&spec, direction));

        let failure = result.unwrap_err();
        assert_eq!(failure.cause, Some(cause), "{direction:?}");
        assert_eq!(failure.phase, TransferPhase::Before);
        assert!(!faulted && !robot.load_mismatch, "{direction:?}");
        let receive = direction == TransferDirection::Receive;
        assert_eq!(
            robot.payload_absent, receive,
            "{direction:?}: no payload where the order said, an alarm"
        );
        assert_eq!(
            robot.settled, receive,
            "{direction:?}: settled at the entry node"
        );
        assert!(robot.paths.is_empty(), "{direction:?}: never drove");
        assert!(robot.lift_orders.is_empty(), "{direction:?}: never lifted");
        assert_eq!(robot.on_dock, [false], "{direction:?}: never on the dock");
        assert!(robot.stages.iter().all(Option::is_none), "{direction:?}");
    }
}

#[test]
fn no_payload_at_the_forks_root_backs_out_without_lifting() {
    let spec = rack(false);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.seats = true;

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PayloadAbsent));
    assert_eq!(failure.phase, TransferPhase::Before);
    assert!(!faulted && !robot.load_mismatch);
    assert_eq!(robot.lift_orders, [UNDER], "never lifted");
    assert_eq!(
        robot.legs,
        [drawn_dock().into.leg, drawn_dock().out.leg],
        "in, and back out along the link"
    );
    assert_eq!(robot.pose, CONTACT);
    assert!(robot.payload_absent, "the alarm is raised");
    assert!(robot.settled, "and settled once back at the entry node");
}

#[test]
fn a_fork_found_empty_after_the_lift_stops_the_robot_there_under_its_alarm() {
    let spec = rack(false);
    let mut robot = forked(&spec, false, FORK, 2_000);

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LoadMismatch));
    assert!(robot.load_mismatch, "the alarm is raised");
    assert!(!faulted, "no link-loss emergency");
    assert_eq!(robot.lift_orders, [UNDER, OVER]);
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
}

#[test]
fn a_robot_with_no_payload_sensor_at_all_trusts_the_upstream() {
    // The upstream says a payload is there and it is not: nothing on the robot can
    // tell, so the work ends as done.
    let spec = rack(false);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.senses_load = false;

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    assert_eq!(result, Ok(()));
    assert!(!robot.loaded);
    assert!(!robot.load_mismatch);
}

/// Without a load sensor of its own, a robot waiting on the sensor at the fork's
/// root has not started the transfer: a payload missing there fails it before
/// the lift moves, and the robot backs out.
#[test]
fn a_payload_missing_at_the_forks_root_fails_before_the_transfer_without_a_load_sensor() {
    let spec = rack(false);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.senses_load = false;
    robot.seats = true;

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PayloadAbsent));
    assert_eq!(failure.phase, TransferPhase::Before);
    assert!(
        !faulted && !robot.load_mismatch,
        "no alarm of a moved payload"
    );
    assert_eq!(
        robot.lift_orders,
        [UNDER],
        "the transfer lift is never ordered"
    );
    assert_eq!(
        robot.legs,
        [drawn_dock().into.leg, drawn_dock().out.leg],
        "backed out"
    );
}

#[test]
fn a_payload_sensor_that_cannot_tell_fails_the_work_before_the_robot_moves() {
    let spec = rack(true);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.scans = true;
    robot.sensors_unsure = true;

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::RobotAction));
    assert!(robot.paths.is_empty(), "never drove");
    assert!(
        robot.stages.iter().all(Option::is_none),
        "never in a stage of work: {:?}",
        robot.stages
    );
    assert!(
        robot.ended_ms >= SENSE_WAIT_MS,
        "waited for a reading: {} ms",
        robot.ended_ms
    );
}

/// A payload sensor fallen silent is late, not unsure: the work waits under its
/// comm-loss alarm past the time an unsure one gets, and goes on once it reads.
#[test]
fn a_payload_sensor_fallen_silent_is_waited_for_and_the_work_goes_on() {
    let spec = rack(true);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.scans = true;
    robot.sensors_silent_until = 3 * SENSE_WAIT_MS;

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    assert!(result.is_ok(), "{result:?}");
    assert!(!robot.paths.is_empty(), "drove in once it read");
}

#[test]
fn a_lift_stopped_short_on_the_transfer_stops_the_robot_there_under_its_alarm() {
    let [transfer, _, _] = seeded_bodies();
    for (spec, name) in [(port(transfer, true), "signalled"), (rack(true), "rack")] {
        let mut robot = forked(&spec, false, FORK, 2_000);
        // Past the height it comes in at, short of the one it lifts to.
        robot.lift.as_mut().unwrap().stalls_at = Some(i32::midpoint(UNDER, OVER));

        let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

        let failure = result.unwrap_err();
        assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight), "{name}");
        assert!(robot.lift_short, "{name}: the alarm is raised");
        assert!(!faulted && !robot.load_mismatch, "{name}: no other alarm");
        assert_eq!(robot.lift_orders, [UNDER, OVER], "{name}");
        assert_eq!(
            robot.legs,
            [drawn_dock().into.leg],
            "{name}: no backing out"
        );
    }
}

/// A model may grade the lift's alarm below a stop. A path sent while the robot
/// waits at the entry node for its lift, and not taken up yet, waits in the command
/// queue: a drive in that fails on the lift stops it there all the same.
#[test]
fn a_drive_in_failed_on_the_lift_stops_its_path_still_in_the_command_queue() {
    let [transfer, _, _] = seeded_bodies();
    for (spec, name) in [(port(transfer, true), "signalled"), (rack(true), "rack")] {
        let fork = Fork {
            leave_within_mm: Some(0),
            wait_ms: 20,
            ..FORK
        };
        let mut robot = forked(&spec, false, fork, 40);
        robot.queue_ms = 200;

        let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

        let failure = result.unwrap_err();
        assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight), "{name}");
        assert!(robot.path.is_none(), "{name}: not taken up before the end");
        robot.settle();
        assert!(
            robot.path.is_none() && robot.duty.task.is_none(),
            "{name}: the failed drive in never starts late"
        );
    }
}

#[test]
fn a_lift_found_short_on_the_cycle_the_drive_in_is_ordered_never_starts_its_path() {
    let [transfer, _, _] = seeded_bodies();
    for (spec, name) in [(port(transfer, true), "signalled"), (rack(true), "rack")] {
        // The entry node lies within the contact node's arrival radius, and the
        // lift is far below the height it comes in at.
        let mut robot = forked(&spec, false, FORK, 40);
        robot.dock.into.arrival_m = Some(2.0);

        let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

        let failure = result.unwrap_err();
        assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight), "{name}");
        assert!(robot.lift_short, "{name}: the alarm is raised");
        assert!(!faulted, "{name}");
        assert!(
            robot.paths.is_empty(),
            "{name}: the failed drive in never starts"
        );
        assert!(
            robot.lift_orders.is_empty(),
            "{name}: nor is the lift moved"
        );
        assert_eq!(robot.on_dock, [false], "{name}: never on the dock");
        assert_eq!(robot.pose, CONTACT, "{name}: still on the entry node");
    }
}

/// Given its pick again in the dock, a fork goes back to the height it comes in at before
/// the robot drives, and one that stops short of it keeps the robot there under its own
/// alarm.
#[test]
fn a_fork_given_its_pick_again_goes_back_to_its_height_before_it_drives_out() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    for stalls_at in [None, Some(UNDER + 40)] {
        let mut robot = forked(&spec, false, FORK, 10);
        robot.pose.x = DOCK.0;
        let lift = robot.lift.as_mut().unwrap();
        (lift.mm, lift.target, lift.stalls_at) = (OVER, OVER, stalls_at);

        let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

        assert_eq!(robot.lift_orders[0], UNDER, "back first");
        if stalls_at.is_none() {
            assert_eq!(result, Ok(()));
            assert_eq!(robot.paths.len(), 3, "out, in, out");
        } else {
            assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::LiftHeight));
            assert!(robot.lift_short);
            assert!(robot.paths.is_empty(), "it does not drive");
        }
    }
}
