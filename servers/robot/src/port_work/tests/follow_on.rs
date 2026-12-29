//! A pick or drop that another follows at the same port, with the robot docked all along.

use super::again::docked_at;
use super::*;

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

/// Told to stay, the robot drives in and moves its payload, and stands docked with nothing
/// left there to look for.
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
        assert!(work.stands_with(None).is_none(), "{direction:?}");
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
