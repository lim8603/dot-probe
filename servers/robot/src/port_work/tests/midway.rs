//! A pick or drop to finish with the payload part way between the robot and the port, as a
//! person has one that failed there gone on with.

use super::again::{docked_at, ends};
use super::*;
use crate::port_work::{MIDWAY_NOT_DOCKED, MIDWAY_NOT_TAKEN_UP};

/// Breaks one part of a robot or its port.
type Breaks = fn(&mut SimRobot);

const WAYS: [TransferDirection; 2] = [TransferDirection::Receive, TransferDirection::Deliver];

/// The port of the standard pick or drop, its protocol taking up a transfer that stopped
/// part way; `material` says what its sensor reads.
fn port_for(direction: TransferDirection, material: bool) -> PortSpec {
    let [transfer, load, _] = seeded_bodies();
    let mut body = match direction {
        TransferDirection::Receive => transfer,
        TransferDirection::Deliver => load,
    };
    body.finish_midway = true;
    port(body, material)
}

/// The standard transfer without signals, taking up one that stopped part way.
fn rack(material: bool) -> PortSpec {
    let mut body = probe_world::protocol::seeded_body(
        probe_world::seeded::SOLUTION_MIGRATIONS,
        "Probe standard signal-less transfer",
    )
    .unwrap();
    body.finish_midway = true;
    PortSpec {
        protocol: PinnedProtocol::new("p-2".into(), 1, "NONE".into(), false, body),
        comm_id: None,
        ..port(seeded_bodies()[0].clone(), material)
    }
}

/// The work at `spec` to finish from midway, retried up to three times where it may be.
fn midway(spec: &PortSpec, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        midway: true,
        ..step(spec, direction, 3)
    }
}

/// The robot stays docked and runs the protocol from its first step: no drive but the one
/// out, once the payload is where it was to go. The robot's own device moves one its load
/// sensor reads as before the transfer.
#[test]
fn a_transfer_is_finished_from_where_the_payload_stopped() {
    for direction in WAYS {
        let receive = direction == TransferDirection::Receive;
        let spec = port_for(direction, receive);
        let mut robot = docked_at(&spec, !receive);

        let (result, faulted) = robot.run(&midway(&spec, direction));

        assert_eq!(result, Ok(()), "{direction:?}");
        assert!(!faulted);
        assert_eq!(robot.loaded, receive, "{direction:?}: the payload moved");
        assert_eq!(ends(&robot), [CONTACT.x], "{direction:?}: only out");
        assert_eq!(robot.on_dock, [true, false]);
    }
}

/// One that has gone as far as the robot's device takes it, seen by both sensors on a pick
/// and by neither on a drop, is the equipment's to finish: the robot leaves only once the
/// port says that it has.
#[test]
fn a_payload_at_the_robots_end_is_finished_by_the_equipment() {
    for direction in WAYS {
        let receive = direction == TransferDirection::Receive;
        for (scenario, finishes) in [(Scenario::Midway, true), (Scenario::Normal, false)] {
            let spec = port_for(direction, receive);
            let mut robot = docked_at(&spec, receive);
            robot.world.set_scenario("A1", scenario);

            let (result, faulted) = robot.run(&midway(&spec, direction));

            assert_eq!(result.is_ok(), finishes, "{direction:?}: {result:?}");
            assert_eq!(faulted, !finishes);
            assert_eq!(robot.paths.len(), usize::from(finishes));
        }
    }
}

/// A robot in front of the dock, in it short of the contact node or outside the docking
/// tolerance there has a payload hanging that any drive would drag: refused, as is a port
/// whose protocol takes none up.
#[test]
fn it_is_refused_anywhere_but_docked_and_where_the_protocol_takes_none_up() {
    for direction in WAYS {
        let receive = direction == TransferDirection::Receive;
        let spec = port_for(direction, receive);
        let start = |spec: &PortSpec, x: f64, theta: f64| {
            let pose = Pose { x, y: 0.0, theta };
            let model = DockingModel::default();
            PortWork::start(&midway(spec, direction), pose, &drawn_dock(), &model, 0)
                .map(|work| work.is_some())
        };

        assert_eq!(start(&spec, DOCK.0, 0.0), Ok(true), "{direction:?}");
        for (x, theta, what) in [
            (CONTACT.x, 0.0, "at the entry node"),
            (DOCK.0 / 2.0, 0.0, "on the way in"),
            (DOCK.0 - 0.015, 0.0, "short of the dock's tolerance"),
            (DOCK.0, 0.03, "aslant"),
        ] {
            let refused = Err(MIDWAY_NOT_DOCKED.to_owned());
            assert_eq!(start(&spec, x, theta), refused, "{direction:?} {what}");
        }

        let mut deaf = spec;
        deaf.protocol.body.finish_midway = false;
        let refused = Err(MIDWAY_NOT_TAKEN_UP.to_owned());
        assert_eq!(start(&deaf, DOCK.0, 0.0), refused);
    }
}

/// A transfer that fails again leaves the robot standing as one that failed as its payload
/// moved does, with nothing tried again: whatever fails it, and though the sensors read as
/// before a transfer.
#[test]
fn one_that_fails_again_stands_there_and_is_not_tried_again() {
    let causes: [(&str, Breaks); 4] = [
        ("the device never moves", |robot| {
            robot.conveyor_stalls = true;
        }),
        ("the device takes nothing up", |robot| {
            robot.conveyor_never_runs = true;
        }),
        ("the equipment is out of reach", |robot| {
            robot.world.set_scenario("A1", Scenario::Silent);
        }),
        ("the equipment stops answering", |robot| {
            robot.world.set_scenario("A1", Scenario::StallAt(4));
        }),
    ];
    for direction in WAYS {
        for (what, fails) in causes {
            let receive = direction == TransferDirection::Receive;
            let spec = port_for(direction, receive);
            let mut robot = docked_at(&spec, !receive);
            fails(&mut robot);

            let (result, faulted) = robot.run(&midway(&spec, direction));

            let failure = result.unwrap_err();
            assert_eq!(
                (failure.phase, failure.retries_used),
                (TransferPhase::During, 0),
                "{direction:?}, {what}"
            );
            assert!(faulted, "{direction:?}, {what}");
            assert!(robot.paths.is_empty(), "{direction:?}, {what}");
            assert_eq!(robot.on_dock, [true]);
        }
    }
}

/// At equipment that trades no signals the sensors that look for the payload ahead of a
/// transfer are not asked: part way it is neither there nor gone. The robot's load sensor
/// still tells whether it came to its end.
#[test]
fn at_a_rack_only_the_end_is_checked() {
    for direction in WAYS {
        let receive = direction == TransferDirection::Receive;
        for stalls in [false, true] {
            // As the sensors must not read before a transfer from its start.
            let spec = rack(!receive);
            let mut robot = docked_at(&spec, !receive);
            (robot.scans, robot.seats) = (true, true);
            robot.conveyor_stalls = stalls;

            let (result, _) = robot.run(&midway(&spec, direction));

            if stalls {
                let failure = result.unwrap_err();
                assert_eq!(
                    (failure.phase, failure.cause),
                    (TransferPhase::During, Some(HandshakeCause::LoadMismatch)),
                    "{direction:?}"
                );
                assert!(robot.load_mismatch && robot.paths.is_empty());
            } else {
                assert_eq!(result, Ok(()), "{direction:?}");
                assert_eq!(robot.loaded, receive);
                assert_eq!(ends(&robot), [CONTACT.x]);
            }
            assert!(!robot.payload_absent);
        }
    }
}

/// At a rack nothing but the robot's load sensor tells the end, so one that reads it before
/// the conveyor runs tells nothing: the robot stands, the conveyor unmoved, and says so.
#[test]
fn at_a_rack_a_load_sensor_at_its_end_from_the_start_finishes_nothing() {
    for direction in WAYS {
        let receive = direction == TransferDirection::Receive;
        let mut robot = docked_at(&rack(receive), receive);

        let (result, _) = robot.run(&midway(&rack(receive), direction));

        let failure = result.expect_err("nothing saw the payload to its end");
        assert_eq!(
            (failure.phase, failure.cause),
            (TransferPhase::During, Some(HandshakeCause::LoadMismatch)),
            "{direction:?}"
        );
        assert!(robot.load_mismatch && robot.paths.is_empty());
        assert_eq!(robot.on_dock, [true]);
    }
}

/// An emergency stop that takes the robot off its task ends the work under that stop, before
/// a person's reset: its lines never go on to where the equipment would move the payload.
#[test]
fn an_emergency_stop_ends_it_before_the_reset() {
    for direction in WAYS {
        let receive = direction == TransferDirection::Receive;
        let spec = port_for(direction, receive);
        let mut robot = docked_at(&spec, !receive);
        let mut work = robot.begin(&midway(&spec, direction), 0);
        let (mut now, mut faulted) = (0, false);
        for _ in 0..5 {
            assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
            now += CYCLE_MS;
        }
        let lines = robot.pio_out.lines;
        robot.left = true;
        robot.duty.fault = RobotFaultState::EmergencyStop;

        let result = robot.cycle(&mut work, now, &mut faulted);

        let failure = result.expect("over at once").unwrap_err();
        assert_eq!(failure.phase, TransferPhase::During, "{direction:?}");
        assert!(faulted, "one reset clears both");
        let error = work.plan.to_lines(work.plan.roles.robot_error);
        assert_eq!(robot.pio_out.lines, lines | error, "{direction:?}");
        assert!(robot.paths.is_empty());
    }
}
