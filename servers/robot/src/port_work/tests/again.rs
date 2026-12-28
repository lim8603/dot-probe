//! Work given again to a robot that stands in the dock, as a person has a failed pick or
//! drop done over.

use super::*;

/// A robot that stands docked at `spec`, `loaded` or not.
pub(super) fn docked_at(spec: &PortSpec, loaded: bool) -> SimRobot {
    let mut robot = SimRobot::new(spec, loaded);
    robot.pose = Pose {
        x: DOCK.0,
        y: DOCK.1,
        theta: 0.0,
    };
    robot
}

/// Where each path the robot was told to drive ends along the dock's line.
pub(super) fn ends(robot: &SimRobot) -> Vec<f64> {
    let end = |path: &Vec<Waypoint>| path.last().unwrap().x;
    robot.paths.iter().map(end).collect()
}

/// A pick and a drop given again in the dock come out to the entry node first and run from
/// their first step.
#[test]
fn work_given_again_in_the_dock_comes_out_first_and_starts_over() {
    let [transfer, load, _] = seeded_bodies();
    for (body, direction) in [
        (transfer, TransferDirection::Receive),
        (load, TransferDirection::Deliver),
    ] {
        let receive = direction == TransferDirection::Receive;
        let spec = port(body, receive);
        let mut robot = docked_at(&spec, !receive);

        let (result, faulted) = robot.run(&step(&spec, direction, 0));

        assert_eq!(result, Ok(()), "{direction:?}");
        assert!(!faulted);
        assert_eq!(robot.loaded, receive, "{direction:?}: the payload moved");
        assert_eq!(ends(&robot), [CONTACT.x, DOCK.0, CONTACT.x], "out, in, out");
    }
}

/// Work given again with the payload seen astray, by neither sensor or by both, moves
/// nothing: the robot stands where it is under `TRANSFER_LOAD_MISMATCH`.
#[test]
fn work_given_again_with_the_payload_astray_moves_nothing_and_says_so() {
    let [transfer, load, _] = seeded_bodies();
    for (body, direction) in [
        (transfer, TransferDirection::Receive),
        (load, TransferDirection::Deliver),
    ] {
        for seen in [false, true] {
            let spec = port(body.clone(), seen);
            let mut robot = docked_at(&spec, seen);

            let (result, _) = robot.run(&step(&spec, direction, 3));

            let failure = result.unwrap_err();
            assert_eq!(
                (failure.phase, failure.cause, failure.payload),
                (
                    TransferPhase::During,
                    Some(HandshakeCause::LoadMismatch),
                    PayloadHolder::Unknown
                )
            );
            assert!(robot.load_mismatch, "{direction:?}, both reading {seen}");
            assert!(robot.paths.is_empty() && robot.device_sent == 0);
            assert_eq!(robot.on_dock.last(), Some(&true));
        }
    }
}

/// A conveyor that goes on running keeps the robot in the dock, which says it stands there.
#[test]
fn a_conveyor_that_does_not_stop_keeps_the_robot_in_the_dock() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = docked_at(&spec, false);
    robot.conveyor_runs_on = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(robot.paths.is_empty(), "it does not drive");
    assert!(robot.halted_in_dock);
}

/// Given its work right after a reset, the robot waits for its device to let go of the
/// stop: a command sent before is dropped.
#[test]
fn work_given_again_right_after_a_reset_waits_for_the_device() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = docked_at(&spec, false);
    let mut work = robot.begin(&step(&spec, TransferDirection::Receive, 0), 0);
    let (mut now, mut faulted) = (0, false);
    let result = loop {
        assert!(now < GIVE_UP_MS);
        if now <= 1_000 {
            robot.mode = RuntimeMode::EStop;
            assert_eq!(robot.device_sent, 0, "{now} ms");
        }
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            break result;
        }
        now += CYCLE_MS;
    };
    assert_eq!(result, Ok(()));
}

/// At equipment that trades no signals the robot's own sensors alone tell, and one at the
/// fork's root that finds no payload to pick keeps the robot there: neither sees it.
#[test]
fn work_given_again_at_a_rack_goes_by_the_robots_own_sensors() {
    let rack = |material: bool| {
        let body = probe_world::protocol::seeded_body(
            probe_world::seeded::SOLUTION_MIGRATIONS,
            "Probe standard signal-less transfer",
        )
        .unwrap();
        PortSpec {
            protocol: PinnedProtocol::new("p-2".into(), 1, "NONE".into(), false, body),
            comm_id: None,
            ..port(seeded_bodies()[0].clone(), material)
        }
    };
    for direction in [TransferDirection::Receive, TransferDirection::Deliver] {
        let receive = direction == TransferDirection::Receive;
        let spec = rack(receive);
        let mut robot = docked_at(&spec, !receive);
        robot.seats = receive;
        let (result, _) = robot.run(&step(&spec, direction, 0));
        assert_eq!(result, Ok(()), "{direction:?}");
        assert_eq!(ends(&robot), [CONTACT.x, DOCK.0, CONTACT.x]);
    }

    let spec = rack(false);
    let mut robot = docked_at(&spec, false);
    robot.seats = true;
    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));
    assert_eq!(
        result.unwrap_err().cause,
        Some(HandshakeCause::LoadMismatch)
    );
    assert!(robot.paths.is_empty() && robot.load_mismatch);
}

/// What a robot left in the dock may drive out by: a device at rest, and its load sensor,
/// the port's and the fleet's word agreeing on where the payload is.
#[test]
fn a_robot_left_in_the_dock_drives_out_only_with_the_payload_clear_of_the_port() {
    use crate::port_work::{AboutToLeave, StaysInDock};
    use probe_device::{PioLink, PioSample};
    use probe_fleet_interface::types::LoadAboard;

    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let robot = docked_at(&spec, false);
    let left = robot
        .begin(&step(&spec, TransferDirection::Receive, 0), 0)
        .left_in_dock()
        .expect("in the dock");
    let material = left.plan.to_lines(left.plan.roles.material);
    let seen = |own: Option<bool>, at_port: Option<bool>, told: LoadAboard| AboutToLeave {
        device: Some(RuntimeMode::Idle),
        lift_mm: None,
        own_load: own,
        pio: PioHeard {
            sample: at_port.map(|on| PioSample {
                inputs: if on { material } else { 0 },
                link: PioLink::Connected,
            }),
            ..PioHeard::default()
        },
        told,
    };
    let laden = || LoadAboard::Laden(Vec::new());
    // Heard before the lines went down with the reset a moment ago.
    let just_reset = |own: bool, at_port: bool| {
        let mut now = seen(Some(own), Some(at_port), LoadAboard::Unknown);
        now.pio.stale = true;
        now
    };
    let between = Some(StaysInDock::PayloadBetween);

    for (now, stays, what) in [
        (seen(Some(true), Some(false), laden()), None, "aboard"),
        (
            seen(Some(false), Some(true), LoadAboard::Empty),
            None,
            "at the port",
        ),
        (
            seen(Some(false), Some(false), LoadAboard::Empty),
            None,
            "carried off",
        ),
        (
            seen(Some(true), None, LoadAboard::Unknown),
            None,
            "the port unheard",
        ),
        (seen(None, Some(true), laden()), None, "no load sensor"),
        (
            seen(Some(true), Some(true), laden()),
            between,
            "seen by both",
        ),
        (just_reset(true, true), between, "seen by both, just reset"),
        (just_reset(true, false), None, "aboard, just reset"),
        (
            seen(Some(false), Some(false), laden()),
            between,
            "seen by neither, said aboard",
        ),
        (
            seen(Some(true), Some(false), LoadAboard::Empty),
            between,
            "said gone",
        ),
    ] {
        assert_eq!(left.stays(&now), stays, "{what}");
    }
    for device in [RuntimeMode::Active, RuntimeMode::Error] {
        let now = AboutToLeave {
            device: Some(device),
            ..seen(Some(true), Some(false), laden())
        };
        assert_eq!(left.stays(&now), Some(StaysInDock::DeviceMoves));
    }
}
