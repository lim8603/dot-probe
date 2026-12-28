//! When the robot shows the equipment its error signal: as it stops for people with its
//! lines up, on the cycle its work ends, and never while it backs out by itself.

use super::again::docked_at;
use super::*;

/// What the robot showed the equipment over a run.
struct Shown {
    result: Result<(), HandshakeFailure>,
    /// Whether it showed its error on a cycle before the last.
    on_the_way: bool,
    /// Whether it showed it on the cycle its work ended.
    at_the_end: bool,
    /// Its other lines on that cycle, and on the one before.
    lines: (u8, u8),
}

/// Runs `step` on `robot` to its end, `act` told of the robot after each cycle.
fn shown(
    robot: &mut SimRobot,
    step: &EquipmentStep,
    mut act: impl FnMut(&mut SimRobot, &PortWork),
) -> Shown {
    let mut work = robot.begin(step, 0);
    let error = work.plan.to_lines(work.plan.roles.robot_error);
    assert_ne!(error, 0, "the protocol has the robot's error signal");
    let (mut now, mut faulted, mut on_the_way, mut before) = (0, false, false, 0);
    loop {
        assert!(now < 3 * GIVE_UP_MS, "the handshake did not end");
        let ended = robot.cycle(&mut work, now, &mut faulted);
        let lines = robot.pio_out.lines;
        if let Some(result) = ended {
            return Shown {
                result,
                on_the_way,
                at_the_end: lines & error != 0,
                lines: (lines & !error, before),
            };
        }
        on_the_way |= lines & error != 0;
        before = lines & !error;
        act(robot, &work);
        now += CYCLE_MS;
    }
}

/// The ways a payload moves, with a port for each.
fn ways() -> [(TransferDirection, PortSpec); 2] {
    let [transfer, load, _] = seeded_bodies();
    [
        (TransferDirection::Receive, port(transfer, true)),
        (TransferDirection::Deliver, port(load, false)),
    ]
}

/// A robot at the entry node of `spec` for work in `direction`, its equipment behaving as
/// `scenario`.
fn robot_for(direction: TransferDirection, spec: &PortSpec, scenario: Scenario) -> SimRobot {
    let robot = SimRobot::new(spec, direction == TransferDirection::Deliver);
    robot.world.set_scenario("A1", scenario);
    robot
}

/// Nothing has moved: the robot backs out with its lines up and drops them at the entry
/// node, to try again or to fail, and tells the equipment of no error. So does one that
/// waited to see whether the payload moved, and found it had not.
#[test]
fn a_robot_that_backs_out_by_itself_shows_no_error() {
    for (direction, spec) in ways() {
        for (stalls, retries, what) in [
            (false, 0, "giving up"),
            (false, 1, "trying again"),
            (true, 0, "its device never moved the payload"),
        ] {
            let scenario = if stalls {
                Scenario::Normal
            } else {
                Scenario::StallAt(4)
            };
            let mut robot = robot_for(direction, &spec, scenario);
            robot.conveyor_stalls = stalls;

            let run = shown(&mut robot, &step(&spec, direction, retries), |_, _| {});

            let failure = run.result.unwrap_err();
            assert_eq!(failure.phase, TransferPhase::Before, "{direction:?} {what}");
            assert_eq!(failure.retries_used, retries, "{direction:?} {what}");
            assert!(!run.on_the_way && !run.at_the_end, "{direction:?} {what}");
            assert_eq!(run.lines.0, 0, "{direction:?} {what}: its lines are down");
        }
    }
}

/// Nothing has moved, but the robot cannot back out: it stands in the dock and says so, one
/// given its work again there too.
#[test]
fn a_robot_that_cannot_back_out_shows_its_error() {
    for (direction, spec) in ways() {
        let mut robot = robot_for(direction, &spec, Scenario::StallAt(4));
        let run = shown(&mut robot, &step(&spec, direction, 0), |robot, work| {
            robot.refuses_aloud = work.docked();
        });
        assert_eq!(run.result.unwrap_err().phase, TransferPhase::Before);
        assert!(!run.on_the_way && run.at_the_end, "{direction:?}");
        assert!(robot.halted_in_dock, "{direction:?}");

        let mut robot = docked_at(&spec, direction == TransferDirection::Deliver);
        robot.conveyor_runs_on = true;
        let run = shown(&mut robot, &step(&spec, direction, 0), |_, _| {});
        assert_eq!(run.result.unwrap_err().phase, TransferPhase::Before);
        assert!(!run.on_the_way && run.at_the_end, "{direction:?}, again");
    }
}

/// The robot fails by itself with the payload on its way or just arrived: it shows its error
/// on the cycle its work ends, over the lines it holds.
#[test]
fn a_robot_that_fails_with_the_payload_moved_shows_its_error_over_its_lines() {
    for (direction, spec) in ways() {
        for (scenario, faults, phase) in [
            (Scenario::Normal, true, TransferPhase::During),
            (Scenario::StallAt(6), false, TransferPhase::During),
            // Its drive out is refused once the payload has landed.
            (Scenario::Normal, false, TransferPhase::After),
        ] {
            let mut robot = robot_for(direction, &spec, scenario);
            robot.faults_as_it_moves = faults;

            let run = shown(&mut robot, &step(&spec, direction, 3), |robot, work| {
                robot.refuses_aloud = work.landed();
            });

            let what = format!("{direction:?} {phase:?} {scenario:?}");
            assert_eq!(run.result.unwrap_err().phase, phase, "{what}");
            assert!(!run.on_the_way, "{what}: not before it failed");
            assert!(run.at_the_end, "{what}");
            assert_ne!(run.lines.0, 0, "{what}");
            assert_eq!(run.lines.0, run.lines.1, "{what}: its lines stay");
        }
    }
}

/// The payload has arrived and the robot is out of the dock: it drops its lines there, and
/// no error is left for the equipment to stop by.
#[test]
fn a_robot_that_fails_at_the_entry_node_shows_no_error() {
    for (direction, spec) in ways() {
        let mut robot = robot_for(direction, &spec, Scenario::StallAt(8));

        let run = shown(&mut robot, &step(&spec, direction, 0), |_, _| {});

        let failure = run.result.unwrap_err();
        assert_eq!(failure.phase, TransferPhase::After, "{direction:?}");
        assert!(!run.on_the_way && !run.at_the_end, "{direction:?}");
        assert_eq!(run.lines.0, 0, "{direction:?}");
    }
}
