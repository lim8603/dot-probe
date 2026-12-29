//! Work given again to a robot that stands in the dock, as a person has a failed pick or
//! drop done over.

use probe_fleet_interface::types::LoadAboard;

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

/// A port that trades no signals, holding a payload or free.
pub(super) fn rack(material: bool) -> PortSpec {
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
#[allow(clippy::too_many_lines, reason = "one table of what the robot reads")]
fn a_robot_left_in_the_dock_drives_out_only_with_the_payload_clear_of_the_port() {
    use crate::port_work::{AboutToLeave, StaysInDock};
    use probe_device::{PioLink, PioSample};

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
    let cut_off = |told: LoadAboard| {
        let mut now = seen(Some(true), Some(true), told);
        now.pio.sample = now.pio.sample.map(|sample| PioSample {
            link: PioLink::Disconnected,
            ..sample
        });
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
            between,
            "the port unheard",
        ),
        (
            seen(Some(true), None, laden()),
            between,
            "said aboard, the port unheard",
        ),
        (cut_off(laden()), between, "said aboard, its link down"),
        (
            seen(Some(false), None, LoadAboard::Empty),
            between,
            "said gone, the port unheard",
        ),
        (
            seen(None, Some(true), laden()),
            between,
            "said aboard, seen at the port",
        ),
        (
            seen(None, Some(false), laden()),
            between,
            "its own sensor unread",
        ),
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
    // Yet to let go of the stop a person has just reset, it was stopped with it and starts
    // nothing by itself.
    let now = AboutToLeave {
        device: Some(RuntimeMode::EStop),
        ..seen(Some(true), Some(false), laden())
    };
    assert_eq!(left.stays(&now), None);
}

/// Work that failed before its payload moved, or once it had arrived, left it at one end: a
/// sensor that cannot be read holds the robot no longer. A robot without a load sensor goes
/// by the fleet's word at a rack.
#[test]
fn what_is_not_known_holds_the_robot_only_where_the_payload_may_hang() {
    use crate::port_work::{AboutToLeave, LeftInDock, StaysInDock};

    let unheard = |own_load: Option<bool>, told: LoadAboard| AboutToLeave {
        device: Some(RuntimeMode::Idle),
        lift_mm: None,
        own_load,
        pio: PioHeard::default(),
        told,
    };
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    // Where the payload was as each failed, and whether it may hang there.
    for (scenario, left_there, hangs) in [
        (Scenario::ErrorAt(6), true, true),
        (Scenario::ErrorAt(7), true, false),
    ] {
        let mut robot = SimRobot::new(&spec, false);
        robot.world.set_scenario("A1", scenario);
        let mut work = robot.begin(&step(&spec, TransferDirection::Receive, 0), 0);
        let (mut now, mut faulted) = (0, false);
        while robot.cycle(&mut work, now, &mut faulted).is_none() {
            assert!(now < GIVE_UP_MS);
            now += CYCLE_MS;
        }
        let left = work.left_in_dock();
        assert_eq!(left.is_some(), left_there);
        let stays = |seen: &AboutToLeave| left.as_ref().and_then(|left| left.stays(seen));
        for own in [Some(true), None] {
            let seen = unheard(own, LoadAboard::Unknown);
            let expected = hangs.then_some(StaysInDock::PayloadBetween);
            assert_eq!(
                stays(&seen),
                expected,
                "{scenario:?}, its own reading {own:?}"
            );
        }
    }

    let rack = PortSpec {
        protocol: PinnedProtocol::new(
            "p-2".into(),
            1,
            "NONE".into(),
            false,
            probe_world::protocol::seeded_body(
                probe_world::seeded::SOLUTION_MIGRATIONS,
                "Probe standard signal-less transfer",
            )
            .unwrap(),
        ),
        comm_id: None,
        ..spec
    };
    let left: LeftInDock = docked_at(&rack, false)
        .begin(&step(&rack, TransferDirection::Receive, 0), 0)
        .left_in_dock()
        .unwrap();
    let laden = LoadAboard::Laden(Vec::new());
    assert_eq!(left.stays(&unheard(None, laden)), None);
    assert_eq!(left.stays(&unheard(None, LoadAboard::Empty)), None);
    assert_eq!(
        left.stays(&unheard(None, LoadAboard::Unknown)),
        Some(StaysInDock::PayloadBetween)
    );
}

/// On a robot of several slots only what the slot of the failed work holds tells whether its
/// payload hangs there: the payload in another tells nothing.
#[test]
fn a_robot_leaves_a_dock_by_what_the_slot_it_worked_holds() {
    use crate::port_work::{AboutToLeave, StaysInDock};
    use probe_fleet_interface::types::AboardPayload;

    let [transfer, _, _] = seeded_bodies();
    let body = probe_world::protocol::seeded_body(
        probe_world::seeded::SOLUTION_MIGRATIONS,
        "Probe standard signal-less transfer",
    );
    let spec = PortSpec {
        protocol: PinnedProtocol::new("p-2".into(), 1, "NONE".into(), false, body.unwrap()),
        comm_id: None,
        ..port(transfer, true)
    };
    let mut step = step(&spec, TransferDirection::Receive, 0);
    step.slot = Some("left".into());
    let left = docked_at(&spec, false).begin(&step, 0).left_in_dock();
    let left = left.unwrap();
    assert_eq!(left.slot(), Some("left"));
    let tote = |slot: &str| AboardPayload::new(Some("tote".into()), Some(slot.into()));
    let unknown = |slot: &str| LoadAboard::of_slots(vec![tote("mid")], vec![slot.into()]);
    for (told, own_load, stays) in [
        (LoadAboard::Laden(vec![tote("right")]), None, false),
        (LoadAboard::Laden(vec![tote("left")]), None, false),
        (unknown("right"), None, false),
        (unknown("left"), None, true),
        // Its sensor and the fleet's word are of the same slot.
        (LoadAboard::Laden(vec![tote("right")]), Some(false), false),
        (LoadAboard::Laden(vec![tote("right")]), Some(true), true),
    ] {
        let seen = AboutToLeave {
            device: Some(RuntimeMode::Idle),
            lift_mm: None,
            own_load,
            pio: PioHeard::default(),
            told: told.clone(),
        };
        let why = stays.then_some(StaysInDock::PayloadBetween);
        assert_eq!(left.stays(&seen), why, "{told:?} {own_load:?}");
    }
}

/// What the robot senses of its payload.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sees {
    Nothing,
    /// The payload where the transfer takes it from.
    Before,
    /// The payload where the transfer takes it to.
    After,
}

/// `robot`, docked at `spec`, is given its work again with `told` the fleet's word on the
/// load, a payload hanging there for all it knew before. Returns how the work ends.
fn given_again(
    robot: &mut SimRobot,
    spec: &PortSpec,
    direction: TransferDirection,
    told: LoadAboard,
) -> Result<(), HandshakeFailure> {
    let step = step(spec, direction, 0);
    let hangs = robot.begin(&step, 0).left_in_dock().unwrap();
    let mut work = robot.begin(&step, 0);
    work.goes_on_from(&hangs, told);
    let (mut now, mut faulted) = (0, false);
    loop {
        assert!(now < GIVE_UP_MS);
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            return result;
        }
        now += CYCLE_MS;
    }
}

/// A pick or drop given again after one that failed on its way comes out of the dock only
/// once it is known where the payload is: by the robot's load sensor, or at a port that
/// trades no signals by the fleet's word where the robot has none. Else it stands there
/// under `TRANSFER_LOAD_MISMATCH`, its device not moved either.
#[test]
fn work_given_again_stays_in_the_dock_until_it_is_known_where_its_payload_is() {
    use LoadAboard::{Empty, Laden, Unknown};
    use TransferDirection::{Deliver, Receive};

    let laden = || Laden(Vec::new());
    let mut wrong = Vec::new();
    for (direction, told, sees, comes_out) in [
        (Receive, Unknown, Sees::Nothing, false),
        (Receive, Empty, Sees::Nothing, true),
        (Receive, laden(), Sees::Nothing, true),
        (Receive, Unknown, Sees::Before, true),
        (Receive, Empty, Sees::Before, true),
        (Receive, laden(), Sees::Before, false),
        (Receive, Empty, Sees::After, false),
        (Deliver, Unknown, Sees::Nothing, false),
        (Deliver, laden(), Sees::Nothing, true),
        (Deliver, Unknown, Sees::Before, true),
        (Deliver, laden(), Sees::Before, true),
        (Deliver, Empty, Sees::Before, false),
        (Deliver, laden(), Sees::After, false),
    ] {
        let case = format!("{direction:?}, told {told:?}, sees {sees:?}");
        let receive = direction == Receive;
        let spec = rack(receive);
        let mut robot = docked_at(&spec, receive == (sees == Sees::After));
        robot.senses_load = sees != Sees::Nothing;
        let result = given_again(&mut robot, &spec, direction, told);
        if result.is_ok() != comes_out {
            wrong.push(case);
            continue;
        }
        if comes_out {
            assert_eq!(ends(&robot), [CONTACT.x, DOCK.0, CONTACT.x], "{case}");
            continue;
        }
        let failure = result.expect_err(&case);
        assert_eq!(
            (failure.phase, failure.payload, failure.cause),
            (
                TransferPhase::During,
                PayloadHolder::Unknown,
                Some(HandshakeCause::LoadMismatch)
            ),
            "{case}"
        );
        assert!(robot.paths.is_empty() && robot.load_mismatch, "{case}");
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// A load sensor the robot has and cannot read is out of order: nobody's word on the load
/// stands for it, neither for work given again nor for a drive, and the robot stays in the
/// dock until a person drives it out.
#[test]
fn a_word_on_the_load_stands_for_no_sensor_that_cannot_be_read() {
    use crate::port_work::{AboutToLeave, StaysInDock};
    use TransferDirection::{Deliver, Receive};

    for (direction, told) in [
        (Receive, LoadAboard::Empty),
        (Deliver, LoadAboard::Laden(Vec::new())),
    ] {
        let spec = rack(direction == Receive);
        let mut robot = docked_at(&spec, direction == Deliver);
        robot.senses_load = false;
        robot.model.senses_load = true;
        let left = robot.begin(&step(&spec, direction, 0), 0).left_in_dock();
        let drive = left.unwrap().stays(&AboutToLeave {
            device: Some(RuntimeMode::Idle),
            lift_mm: None,
            own_load: None,
            pio: PioHeard::default(),
            told: told.clone(),
        });
        let work = given_again(&mut robot, &spec, direction, told);
        assert_eq!(
            (drive, work.map_err(|failure| failure.cause)),
            (
                Some(StaysInDock::PayloadBetween),
                Err(Some(HandshakeCause::LoadMismatch))
            ),
            "{direction:?}"
        );
        assert!(robot.paths.is_empty() && robot.load_mismatch);
    }
}

/// At a port that trades signals the robot's load sensor and the port's both have to tell,
/// whatever the fleet says, and what the module hears of another port tells nothing.
#[test]
fn work_given_again_over_signals_goes_by_both_sensors() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let receive = TransferDirection::Receive;
    let mut robot = docked_at(&spec, false);
    assert_eq!(
        given_again(&mut robot, &spec, receive, LoadAboard::Unknown),
        Ok(())
    );

    let mut robot = docked_at(&spec, false);
    robot.senses_load = false;
    let failure = given_again(&mut robot, &spec, receive, LoadAboard::Empty).unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LoadMismatch));
    assert!(robot.paths.is_empty() && robot.load_mismatch);

    let other = PortSpec {
        comm_id: Some("STK09Z".into()),
        ..spec.clone()
    };
    let hangs = docked_at(&other, false)
        .begin(&step(&other, receive, 0), 0)
        .left_in_dock()
        .unwrap();
    let mut robot = docked_at(&spec, false);
    let mut work = robot.begin(&step(&spec, receive, 0), 0);
    work.goes_on_from(&hangs, LoadAboard::Empty);
    let (mut now, mut faulted) = (0, false);
    let result = loop {
        assert!(now < GIVE_UP_MS);
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            break result;
        }
        now += CYCLE_MS;
    };
    assert_eq!(
        result.unwrap_err().cause,
        Some(HandshakeCause::LoadMismatch)
    );
    assert!(robot.paths.is_empty(), "the port it hung at is another");
}

/// Work for another slot of the robot in the same dock is kept there for the payload that may
/// hang at the slot worked before, by the sensor of that one: its own says nothing of it.
#[test]
fn work_for_another_slot_waits_for_what_the_one_before_holds() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let of = |slot: &str| EquipmentStep {
        slot: Some(slot.into()),
        ..step(&spec, TransferDirection::Receive, 0)
    };
    for (reads, comes_out) in [(Some(false), true), (None, false)] {
        let mut robot = docked_at(&spec, false);
        let hangs = robot.begin(&of("left"), 0).left_in_dock().unwrap();
        robot.left_slot = Some(OtherSlot(reads));
        let mut work = robot.begin(&of("right"), 0);
        work.goes_on_from(&hangs, LoadAboard::Unknown);
        let (mut now, mut faulted) = (0, false);
        let result = loop {
            assert!(now < GIVE_UP_MS);
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            now += CYCLE_MS;
        };
        let cause = result.err().and_then(|failure| failure.cause);
        let stays = (!comes_out).then_some(HandshakeCause::LoadMismatch);
        assert_eq!(cause, stays, "{reads:?}");
    }
}

/// People take the robot over as its drive out is ordered, and give it back. Where it stands
/// docked still, whether the runtime has the path or refused it for the switch, it looks at
/// its payload once more: one they left part way keeps it there, and the path ordered before
/// is let go. One they left as it was lets it out.
#[test]
fn a_robot_taken_over_as_it_sets_off_looks_at_its_payload_again() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    for queue_ms in [0, 200] {
        // What both the robot's sensor and the port's read as it is given back; `None` as
        // they read before.
        for left_reading in [Some(false), Some(true), None] {
            let case = format!("queue {queue_ms} ms, both read {left_reading:?}");
            let mut robot = docked_at(&spec, false);
            robot.queue_ms = queue_ms;
            robot.path_cycles = 40;
            robot.glides = true;
            let mut work = robot.begin(&step(&spec, TransferDirection::Receive, 0), 0);
            let (mut now, mut faulted) = (0, false);
            while robot.on_dock_at_paths.is_empty() {
                assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
                now += CYCLE_MS;
            }
            robot.duty.mode = probe_robot::RobotModeState::Manual;
            if let Some(reading) = left_reading {
                robot.loaded = reading;
                robot.material.store(reading, Ordering::Release);
            }
            // The person has it stand where it docked.
            let ordered = now;
            while now < ordered + 3_000 {
                assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
                let stage = robot.stages.last().copied().flatten();
                assert_eq!(stage, Some(WorkStage::Undocking), "{case}: its fields");
                robot.pose = docked_at(&spec, false).pose;
                now += CYCLE_MS;
            }
            let docked = work.docked();
            robot.duty.mode = probe_robot::RobotModeState::Automatic;
            let mut result = None;
            while result.is_none() {
                assert!(now < GIVE_UP_MS);
                result = robot.cycle(&mut work, now, &mut faulted);
                now += CYCLE_MS;
            }
            let ended = result.unwrap().map_err(|failure| failure.cause);
            if left_reading.is_some() {
                assert_eq!(ended, Err(Some(HandshakeCause::LoadMismatch)), "{case}");
                assert!(robot.paths.len() <= 1, "{case}: no path but the first");
                assert!((robot.pose.x - DOCK.0).abs() < 0.01, "{case}");
            } else {
                assert_eq!(ended, Ok(()), "{case}");
            }
            assert!(docked, "{case}: it stood docked as they had it");
        }
    }
}

/// People take the robot over as it is told out of the dock, its transfer done, and give it
/// back where it docked: it goes on only with the payload still where the transfer took it.
/// A port the equipment has emptied since a drop is as good as one that holds it.
#[test]
fn a_robot_taken_over_after_its_transfer_looks_before_it_goes() {
    let [transfer, load, _] = seeded_bodies();
    let pick = TransferDirection::Receive;
    let drop = TransferDirection::Deliver;
    // What the robot's sensor and the port's read as it is given back.
    for (direction, own, at_port, goes) in [
        (pick, true, false, true),
        (pick, false, false, false),
        (pick, false, true, false),
        (pick, true, true, false),
        (drop, false, true, true),
        (drop, false, false, true),
        (drop, true, false, false),
        (drop, true, true, false),
    ] {
        let case = format!("{direction:?}, robot {own}, port {at_port}");
        let body = if direction == pick { &transfer } else { &load };
        let spec = port(body.clone(), direction == pick);
        let mut robot = SimRobot::new(&spec, direction == drop);
        robot.path_cycles = 40;
        robot.glides = true;
        let mut work = robot.begin(&step(&spec, direction, 0), 0);
        let (mut now, mut faulted) = (0, false);
        while robot.paths.len() < 2 {
            assert!(now < GIVE_UP_MS);
            assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
            now += CYCLE_MS;
        }
        assert_eq!(ends(&robot), [DOCK.0, CONTACT.x], "{case}");
        robot.duty.mode = probe_robot::RobotModeState::Manual;
        robot.loaded = own;
        robot.material.store(at_port, Ordering::Release);
        let ordered = now;
        while now < ordered + 3_000 {
            robot.pose = docked_at(&spec, false).pose;
            assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
            now += CYCLE_MS;
        }
        robot.pose = docked_at(&spec, false).pose;
        robot.duty.mode = probe_robot::RobotModeState::Automatic;
        let mut result = None;
        while result.is_none() {
            assert!(now < GIVE_UP_MS);
            result = robot.cycle(&mut work, now, &mut faulted);
            now += CYCLE_MS;
        }
        if goes {
            // Out, whatever the protocol makes of the port's signals from there.
            assert_eq!(robot.pose, CONTACT, "{case}");
            assert!(!robot.load_mismatch, "{case}");
            continue;
        }
        let failure = result.unwrap().expect_err(&case);
        assert_eq!(
            (failure.cause, failure.payload),
            (Some(HandshakeCause::LoadMismatch), PayloadHolder::Unknown),
            "{case}"
        );
        assert!((robot.pose.x - DOCK.0).abs() < 0.01, "{case}: it stays");
        assert!(work.left_in_dock().is_some(), "{case}");
    }
}

/// Work at another port of the same dock, kept in it for the payload that hangs at the first,
/// leaves the robot knowing of that one however often it is given: neither it nor a drive
/// takes the robot out. Given its own work again the module hears the first port once more,
/// and the robot comes out.
#[test]
fn a_payload_that_hangs_at_one_port_is_not_forgotten_for_work_at_another() {
    use crate::port_work::{AboutToLeave, StaysInDock};

    let [transfer, _, _] = seeded_bodies();
    let receive = TransferDirection::Receive;
    let first = port(transfer, true);
    let other = PortSpec {
        comm_id: Some("STK09Z".into()),
        ..first.clone()
    };
    let mut hangs = docked_at(&first, false)
        .begin(&step(&first, receive, 0), 0)
        .left_in_dock()
        .unwrap();
    let mut offer = |spec: &PortSpec, silent: bool| {
        let mut robot = docked_at(spec, false);
        if silent {
            robot.world.set_scenario("A1", Scenario::Silent);
        }
        let mut work = robot.begin(&step(spec, receive, 0), 0);
        work.goes_on_from(&hangs, LoadAboard::Unknown);
        let (mut now, mut faulted) = (0, false);
        let result = loop {
            assert!(now < GIVE_UP_MS);
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            now += CYCLE_MS;
        };
        let left = work.stands_with(Some(&hangs));
        let drive = left.as_ref().and_then(|left| {
            left.stays(&AboutToLeave {
                device: Some(RuntimeMode::Idle),
                lift_mm: None,
                own_load: Some(robot.loaded),
                pio: PioHeard {
                    sample: robot.pio.latest_sample(),
                    ..PioHeard::default()
                },
                told: LoadAboard::Unknown,
            })
        });
        if let Some(left) = left {
            hangs = left;
        }
        (result.map_err(|f| f.cause), robot.paths.is_empty(), drive)
    };
    let stays = Some(StaysInDock::PayloadBetween);
    for time in 0..3 {
        assert_eq!(
            offer(&other, false),
            (Err(Some(HandshakeCause::LoadMismatch)), true, stays),
            "offer {time}"
        );
    }
    assert_eq!(
        offer(&other, true),
        (Err(Some(HandshakeCause::NoSignal)), true, stays)
    );
    assert_eq!(offer(&first, false), (Ok(()), false, None));
}

/// The robot counts as left in the dock until it is back at the entry node, however it got
/// there: a person who drove it out by hand has it drive on.
#[test]
fn a_robot_driven_out_by_hand_is_no_longer_left_in_the_dock() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let left = docked_at(&spec, false)
        .begin(&step(&spec, TransferDirection::Receive, 0), 0)
        .left_in_dock()
        .unwrap();
    let at = |x: f64, y: f64| left.holds(Pose { x, y, theta: 0.3 });
    assert!(at(DOCK.0, 0.0) && at(DOCK.0 / 2.0, 0.0) && at(DOCK.0 + 0.1, 0.1));
    assert!(!at(CONTACT.x, 0.0) && !at(-1.0, 0.0) && !at(DOCK.0, 3.0));
}

/// An emergency stop that takes a docked robot off its pick or drop ends the work under that
/// stop: left to its step's time, its lines would ask the equipment for the payload after
/// the reset, as the robot is given a drive out.
#[test]
fn an_emergency_stop_ends_the_work_of_a_docked_robot_before_the_reset() {
    let [transfer, load, _] = seeded_bodies();
    for (body, direction) in [
        (transfer, TransferDirection::Receive),
        (load, TransferDirection::Deliver),
    ] {
        let receive = direction == TransferDirection::Receive;
        let spec = port(body, receive);
        let mut robot = SimRobot::new(&spec, !receive);
        robot.world.set_scenario("A1", Scenario::StallAt(4));
        let mut work = robot.begin(&step(&spec, direction, 3), 0);
        let (mut now, mut faulted) = (0, false);
        while !work.docked() {
            assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
            now += CYCLE_MS;
        }
        robot.left = true;
        robot.duty.fault = RobotFaultState::EmergencyStop;
        let stopped = now;
        let result = loop {
            assert!(now < stopped + 2_000, "{direction:?}: it goes on");
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            now += CYCLE_MS;
        };

        assert_eq!(result.unwrap_err().phase, TransferPhase::Before);
        assert!(!faulted, "{direction:?}: nothing moved");
        assert!(
            robot.halted_in_dock,
            "{direction:?}: it says it stands there"
        );
        assert_eq!(ends(&robot), [DOCK.0], "{direction:?}: only in");
    }
}

/// Equipment that raises its error once the payload has arrived leaves the robot in the dock
/// with its lines up: it stops for a person and says so.
#[test]
fn an_error_after_the_transfer_halts_the_robot_in_the_dock_for_a_person() {
    let [transfer, load, _] = seeded_bodies();
    for (body, direction) in [
        (transfer, TransferDirection::Receive),
        (load, TransferDirection::Deliver),
    ] {
        let receive = direction == TransferDirection::Receive;
        let spec = port(body, receive);
        let mut robot = SimRobot::new(&spec, !receive);
        robot.world.set_scenario("A1", Scenario::ErrorAt(7));

        let (result, faulted) = robot.run(&step(&spec, direction, 0));

        let failure = result.unwrap_err();
        assert_eq!(
            (failure.phase, failure.cause),
            (TransferPhase::After, Some(HandshakeCause::Interlock)),
            "{direction:?}"
        );
        assert!(!faulted && robot.stage_timeouts.is_empty());
        assert!(robot.halted_in_dock, "{direction:?}");
    }
}

/// A robot given its work again in the dock ends it under an emergency stop just as well
/// before it has come out: waiting for the equipment, and looking at where the payload is.
#[test]
fn an_emergency_stop_ends_work_given_again_before_the_robot_has_come_out() {
    let [transfer, _, _] = seeded_bodies();
    for (scenario, stale, waits) in [
        (Scenario::Silent, false, "for the equipment"),
        (Scenario::Normal, true, "for an answer to its lines"),
        (Scenario::Normal, false, "for its device"),
    ] {
        let spec = port(transfer.clone(), true);
        let mut robot = docked_at(&spec, false);
        robot.world.set_scenario("A1", scenario);
        robot.pio_stale = stale;
        let mut work = robot.begin(&step(&spec, TransferDirection::Receive, 3), 0);
        let (mut now, mut faulted) = (0, false);
        while now < 500 {
            robot.mode = RuntimeMode::EStop;
            assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
            now += CYCLE_MS;
        }
        robot.left = true;
        robot.duty.fault = RobotFaultState::EmergencyStop;
        let stopped = now;
        let result = loop {
            assert!(now < stopped + 200, "waiting {waits}, it goes on");
            robot.mode = RuntimeMode::EStop;
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            now += CYCLE_MS;
        };

        let failure = result.unwrap_err();
        assert_eq!(
            (failure.phase, failure.cause),
            (TransferPhase::Before, Some(HandshakeCause::RobotAction)),
            "waiting {waits}"
        );
        assert_eq!(
            (faulted, ends(&robot)),
            (false, Vec::new()),
            "waiting {waits}"
        );
        assert!(robot.halted_in_dock, "it says it stands there");
    }
}

/// Work that ends once its payload has landed says it is where the transfer took it, also
/// where no sensor is left to tell: at a rack, and with the equipment's link gone. One that
/// reads otherwise since leaves it unknown.
#[test]
fn a_payload_that_landed_is_where_the_transfer_took_it_when_the_work_ends() {
    let [transfer, load, _] = seeded_bodies();
    let (robot_has, port_has) = (PayloadHolder::Robot, PayloadHolder::Equipment);
    for (spec, receive, senses, lost, holder, what) in [
        (
            rack(false),
            false,
            true,
            false,
            port_has,
            "a drop at a rack",
        ),
        (
            rack(false),
            false,
            false,
            false,
            port_has,
            "an unsensed drop at a rack",
        ),
        (
            rack(true),
            true,
            false,
            false,
            robot_has,
            "an unsensed pick at a rack",
        ),
        (
            port(load, false),
            false,
            true,
            true,
            port_has,
            "a drop, the link gone",
        ),
        (
            port(transfer, true),
            true,
            true,
            true,
            robot_has,
            "a pick, the link gone",
        ),
        (
            rack(true),
            true,
            true,
            true,
            PayloadHolder::Unknown,
            "a pick fallen off",
        ),
    ] {
        let direction = if receive {
            TransferDirection::Receive
        } else {
            TransferDirection::Deliver
        };
        let mut robot = SimRobot::new(&spec, !receive);
        robot.senses_load = senses;
        let mut work = robot.begin(&step(&spec, direction, 0), 0);
        let (mut now, mut faulted) = (0, false);
        while !work.landed() {
            assert!(now < GIVE_UP_MS, "{what}: never landed");
            let ended = robot.cycle(&mut work, now, &mut faulted);
            assert!(ended.is_none(), "{what}: {ended:?}");
            now += CYCLE_MS;
        }
        if lost && spec.comm_id.is_some() {
            robot.world.set_scenario("A1", Scenario::Silent);
        } else if lost {
            robot.loaded = false;
        }
        robot.left = true;
        robot.duty.fault = RobotFaultState::EmergencyStop;
        let result = loop {
            assert!(now < GIVE_UP_MS, "{what}: it goes on");
            if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                break result;
            }
            now += CYCLE_MS;
        };
        let failure = result.unwrap_err();
        assert_eq!(
            (failure.phase, failure.payload),
            (TransferPhase::After, holder),
            "{what}"
        );
    }
}

/// Runs `step` on `robot` until it ends, and returns how with the work.
fn work_to_the_end(robot: &mut SimRobot, step: &EquipmentStep) -> (HandshakeFailure, PortWork) {
    let mut work = robot.begin(step, 0);
    let (mut now, mut faulted) = (0, false);
    loop {
        assert!(now < GIVE_UP_MS);
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            return (result.unwrap_err(), work);
        }
        now += CYCLE_MS;
    }
}

/// A payload that stopped on its way hangs there still after work given again in the dock
/// that moved nothing, whatever the port of that work; one that came out of the dock first
/// has left what hung there behind.
#[test]
fn work_that_moved_nothing_leaves_the_payload_where_it_may_hang() {
    use crate::port_work::{AboutToLeave, StaysInDock};

    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let pick = step(&spec, TransferDirection::Receive, 0);
    let mut robot = SimRobot::new(&spec, false);
    robot.faults_as_it_moves = true;
    let (failure, work) = work_to_the_end(&mut robot, &pick);
    assert_eq!(failure.phase, TransferPhase::During);
    let hangs = work.stands_with(None).expect("in the dock");

    let unheard = AboutToLeave {
        device: Some(RuntimeMode::Idle),
        lift_mm: None,
        own_load: Some(false),
        pio: PioHeard::default(),
        told: LoadAboard::Unknown,
    };
    assert_eq!(hangs.stays(&unheard), Some(StaysInDock::PayloadBetween));

    let mut robot = docked_at(&spec, false);
    robot.world.set_scenario("A1", Scenario::Silent);
    let (failure, work) = work_to_the_end(&mut robot, &pick);
    assert_eq!(failure.phase, TransferPhase::Before);
    let still = work.stands_with(Some(&hangs)).expect("in the dock");
    assert_eq!(still.stays(&unheard), Some(StaysInDock::PayloadBetween));
    let found_none = work.stands_with(None).expect("in the dock");
    assert_eq!(
        found_none.stays(&unheard),
        None,
        "nothing hung there before"
    );

    // Both sensors read, the payload is known to be aboard, unless the module has talked
    // to another port since: what it hears may be that one's.
    let clear = AboutToLeave {
        own_load: Some(true),
        pio: PioHeard {
            sample: Some(probe_device::PioSample {
                inputs: 0,
                link: probe_device::PioLink::Connected,
            }),
            ..PioHeard::default()
        },
        ..unheard.clone()
    };
    assert_eq!(still.stays(&clear), None);
    let other = PortSpec {
        comm_id: Some("STK09Z".into()),
        ..spec.clone()
    };
    let mut robot = docked_at(&other, false);
    robot.world.set_scenario("A1", Scenario::Silent);
    let other = step(&other, TransferDirection::Receive, 0);
    let (_, work) = work_to_the_end(&mut robot, &other);
    let still = work.stands_with(Some(&hangs)).expect("in the dock");
    assert_eq!(still.stays(&clear), Some(StaysInDock::PayloadBetween));

    // It came out, went in again, and failed there before its payload moved.
    let mut robot = docked_at(&spec, false);
    robot.world.set_scenario("A1", Scenario::StallAt(4));
    let mut work = robot.begin(&pick, 0);
    let (mut now, mut faulted) = (0, false);
    while ends(&robot).len() < 2 || !work.docked() {
        assert!(now < GIVE_UP_MS);
        assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
        now += CYCLE_MS;
    }
    robot.left = true;
    robot.duty.fault = RobotFaultState::EmergencyStop;
    while robot.cycle(&mut work, now, &mut faulted).is_none() {
        assert!(now < GIVE_UP_MS);
        now += CYCLE_MS;
    }
    let new = work.stands_with(Some(&hangs)).expect("in the dock");
    assert_eq!(new.stays(&unheard), None, "the robot was out of the dock");
}
