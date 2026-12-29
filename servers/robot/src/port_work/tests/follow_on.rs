//! A pick or drop that another follows at the same port, with the robot docked all along.

use super::again::docked_at;
use super::*;
use crate::port_work::{AboutToLeave, LeftInDock, StaysInDock};
use probe_device::{PioLink, PioSample};
use probe_fleet_interface::types::LoadAboard;

/// A pick or drop at `spec`, whose protocol takes the next up in the dock.
fn followed(spec: &PortSpec, direction: TransferDirection) -> EquipmentStep {
    let mut step = step(spec, direction, 0);
    step.protocol.as_mut().expect("a protocol").body.follow_on = true;
    step
}

fn ports() -> [(TransferDirection, PortSpec); 2] {
    let [transfer, load, _] = seeded_bodies();
    [
        (TransferDirection::Receive, port(transfer, true)),
        (TransferDirection::Deliver, port(load, false)),
    ]
}

/// Runs `work` with `robot` to its end.
fn run(robot: &mut SimRobot, work: &mut PortWork) -> Result<(), HandshakeFailure> {
    let (mut now, mut faulted) = (0, false);
    loop {
        assert!(now < GIVE_UP_MS, "the work never ended");
        if let Some(result) = robot.cycle(work, now, &mut faulted) {
            return result;
        }
        now += CYCLE_MS;
    }
}

/// What a robot stands in the dock of `spec` with once `direction` is done and it stays, and
/// what it reads there: `own` its sensor, `at_port` the port's, `told` the fleet's word.
fn stayed(
    spec: &PortSpec,
    direction: TransferDirection,
) -> (LeftInDock, impl Fn(bool, bool, LoadAboard) -> AboutToLeave) {
    let mut robot = SimRobot::new(spec, direction == TransferDirection::Deliver);
    let mut work = robot.begin(&followed(spec, direction), 0);
    work.stay_docked();
    assert_eq!(run(&mut robot, &mut work), Ok(()));
    let left = work.stands_with(None).expect("in the dock");
    let material = left.plan.to_lines(left.plan.roles.material);
    let seen = move |own, at_port, told| AboutToLeave {
        device: Some(RuntimeMode::Idle),
        lift_mm: None,
        own_load: Some(own),
        pio: PioHeard {
            sample: Some(PioSample {
                inputs: if at_port { material } else { 0 },
                link: PioLink::Connected,
            }),
            ..PioHeard::default()
        },
        told,
    };
    (left, seen)
}

/// A robot that stays in the dock with its work done leaves it, or takes the next work up
/// there, only with the payload where the fleet says it is: people may have moved it back
/// since. The next payload standing at the port, or the one just put there, is in no one's way.
#[test]
fn a_robot_that_stayed_leaves_with_its_payload_where_it_was_taken() {
    let laden = || LoadAboard::Laden(Vec::new());
    for (direction, spec) in ports() {
        let (left, seen) = stayed(&spec, direction);
        let receive = direction == TransferDirection::Receive;
        let word = |aboard: bool| if aboard { laden() } else { LoadAboard::Empty };
        for at_port in [false, true] {
            let case = format!("{direction:?}, port {at_port}");
            assert_eq!(
                left.stays(&seen(receive, at_port, word(receive))),
                None,
                "{case}"
            );
            assert_eq!(
                left.stays(&seen(!receive, at_port, word(receive))),
                Some(StaysInDock::PayloadBetween),
                "{case}"
            );
        }
    }
}

/// Another transfer starts where the robot stands only after one that ended well with nobody
/// at the robot since it docked. One that failed there, or that people had the robot after,
/// lets none follow.
#[test]
fn nothing_follows_on_after_work_that_failed_or_people_who_had_the_robot() {
    let [(direction, spec), _] = ports();
    let (mut left, _) = stayed(&spec, direction);
    assert!(left.follows());
    left.interrupted();
    assert!(!left.follows());

    let mut robot = SimRobot::new(&spec, false);
    robot.world.set_scenario("A1", Scenario::ErrorAt(6));
    let mut work = robot.begin(&followed(&spec, direction), 0);
    work.stay_docked();
    assert!(run(&mut robot, &mut work).is_err());
    let left = work.stands_with(None).expect("in the dock");
    assert!(!left.follows());

    // Taken over once its payload had landed, and given back with it in place.
    let mut robot = SimRobot::new(&spec, false);
    let mut work = robot.begin(&followed(&spec, direction), 0);
    work.stay_docked();
    let (mut now, mut faulted) = (0, false);
    let mut result = None;
    while result.is_none() {
        assert!(now < GIVE_UP_MS);
        let taken = work.landed() && now % 200 < 100;
        robot.duty.mode = if taken {
            probe_robot::RobotModeState::Manual
        } else {
            probe_robot::RobotModeState::Automatic
        };
        result = robot.cycle(&mut work, now, &mut faulted);
        now += CYCLE_MS;
    }
    assert_eq!(result, Some(Ok(())));
    assert!(!work.stands_with(None).expect("in the dock").follows());
}

/// Work that starts docked and gets no answer stays there while a payload may hang in the
/// dock, in its own slot or another: it would come out with that one dragged along.
#[test]
fn the_next_work_stays_where_a_payload_may_hang() {
    let [(direction, spec), _] = ports();
    let mut robot = docked_at(&spec, false);
    robot.world.set_scenario("A1", Scenario::Silent);
    robot.others_agree = false;
    let mut step = followed(&spec, direction);
    step.already_docked = true;
    let mut work = robot.begin(&step, 0);
    let failure = run(&mut robot, &mut work).unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LoadMismatch));
    assert!(robot.paths.is_empty(), "it does not drive");
    assert!(robot.load_mismatch);
}

/// Told to stay, the robot drives in and moves its payload, and stands docked.
#[test]
fn a_robot_told_to_stay_ends_its_work_docked() {
    for (direction, spec) in ports() {
        let deliver = direction == TransferDirection::Deliver;
        let mut robot = SimRobot::new(&spec, deliver);
        let mut work = robot.begin(&followed(&spec, direction), 0);
        work.stay_docked();
        assert_eq!(run(&mut robot, &mut work), Ok(()), "{direction:?}");
        assert_eq!(robot.loaded, !deliver);
        assert_eq!(robot.paths.len(), 1, "{direction:?}: the way in alone");
        assert!((robot.pose.x - DOCK.0).abs() < 0.01, "{direction:?}");
        assert!(work.stands_with(None).is_some(), "{direction:?}");
    }
}

/// The work that follows starts where the robot stands, and comes out at its end unless it is
/// told to stay as well.
#[test]
fn the_next_work_starts_with_no_drive_in() {
    for (direction, spec) in ports() {
        for stays in [false, true] {
            let case = format!("{direction:?}, stays {stays}");
            let deliver = direction == TransferDirection::Deliver;
            let mut robot = docked_at(&spec, deliver);
            let mut step = followed(&spec, direction);
            step.already_docked = true;
            let mut work = robot.begin(&step, 0);
            if stays {
                work.stay_docked();
            }
            assert_eq!(run(&mut robot, &mut work), Ok(()), "{case}");
            assert_eq!(robot.loaded, !deliver, "{case}");
            assert_eq!(robot.paths.len(), usize::from(!stays), "{case}");
            let out = (robot.pose.x - DOCK.0).abs() > 0.1;
            assert_eq!(out, !stays, "{case}");
        }
    }
}

/// Work that starts docked and fails before its payload moves comes out of the dock, and the
/// one it is given again drives in as any other.
#[test]
fn the_next_work_comes_out_where_the_equipment_does_not_answer() {
    let [(direction, spec), _] = ports();
    for stays in [false, true] {
        let mut robot = docked_at(&spec, false);
        robot.world.set_scenario("A1", Scenario::Silent);
        let mut step = followed(&spec, direction);
        step.already_docked = true;
        let mut work = robot.begin(&step, 0);
        if stays {
            work.stay_docked();
        }
        let failure = run(&mut robot, &mut work).unwrap_err();
        assert_eq!(failure.phase, TransferPhase::Before);
        assert_eq!(robot.paths.len(), 1, "stays {stays}");
        assert!((robot.pose.x - DOCK.0).abs() > 0.1, "stays {stays}");
        assert!(work.left_in_dock().is_none());
    }
}

/// A charge where the robot stands, done or stopped early, tells nothing of the payload: what
/// the work before left the robot with stands as it was, and none before leaves nothing.
#[test]
fn a_charge_in_the_dock_leaves_what_the_work_before_did() {
    use super::charge::{at_charger, charge};
    let [(direction, spec), _] = ports();
    let laden = || LoadAboard::Laden(Vec::new());
    for stopped in [false, true] {
        let charges = |before: Option<&LeftInDock>| {
            let (mut robot, step, link) = at_charger();
            robot.pose = docked_at(&spec, false).pose;
            let run = charge(&mut robot, &step, &link, |_, work, powered| {
                work.stay_docked();
                if stopped && powered == 10 {
                    work.stop_charge(crate::port_work::ChargeStop::Fleet);
                }
            });
            assert_eq!(run.result, Ok(()));
            assert!(run.work.on_dock());
            run.work.stands_with(before)
        };
        // Failed once its payload had arrived.
        let (done, seen) = stayed(&spec, direction);
        let mut robot = SimRobot::new(&spec, false);
        robot.world.set_scenario("A1", Scenario::ErrorAt(7));
        let mut work = robot.begin(&followed(&spec, direction), 0);
        work.stay_docked();
        assert!(run(&mut robot, &mut work).is_err());
        let failed = work.stands_with(None).expect("in the dock");
        let between = Some(StaysInDock::PayloadBetween);
        let after = charges(Some(&failed)).expect("in the dock");
        assert_eq!(after.stays(&seen(false, false, laden())), between);
        assert!(!after.follows(), "nothing follows on work that failed");

        let after = charges(Some(&done)).expect("in the dock");
        assert_eq!(after.stays(&seen(true, false, laden())), None);
        assert_eq!(after.stays(&seen(false, false, laden())), between);
        assert!(after.follows(), "the transfer before it ended well");

        assert!(charges(None).is_none(), "a charge alone lets none follow");
    }
}
