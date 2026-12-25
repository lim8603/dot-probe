//! Transfers on a robot whose operating switch leaves automatic on the way, turned by
//! a person or no longer read. The switch is turned at every cycle of a run in turn, so
//! no moment of it is left out.

use super::{HOUR, R_ERROR, Script, TICK_MS, World, deliver_plan, receive_plan};
use crate::executor::{
    ActionFailure, Cause, DriveTo, Event, Executor, Inputs, Mode, Outputs, Phase, Progress,
    TransferCommand,
};
use crate::plan::{Direction, Plan};

/// How a transfer order that ran and then failed is reported.
const FAILED: Progress = Progress::Failed(ActionFailure::Blocked);

/// Longer than any step of the plans may take, in ms.
const AWAY_MS: u64 = 1_800_000;

fn plan(direction: Direction) -> Plan {
    match direction {
        Direction::Receive => receive_plan(0),
        Direction::Deliver => deliver_plan(),
    }
}

/// Whether the equipment may move the payload for the robot in the step `out` says the
/// run is in, or the robot's device moves it: past the docking, until the device is
/// done and the robot's sensor reads the goal.
fn hands_over(direction: Direction, out: &Outputs, inputs: &Inputs) -> bool {
    let landed = inputs
        .transfer
        .is_some_and(|r| r.progress == Progress::Done)
        && inputs.own_load == Some(direction == Direction::Receive);
    matches!(out.step, Some(4..=6)) && !landed
}

/// A run whose switch leaves automatic for `mode` before its cycle `at`.
struct Turned {
    world: World,
    executor: Executor,
    /// The outputs of the cycle that first saw the switch turned.
    first: Outputs,
    /// The payload was changing hands then.
    handing_over: bool,
}

/// Runs to cycle `at` and turns the switch there; `None` for a run over by then.
fn turned(direction: Direction, mode: Mode, at: u64) -> Option<Turned> {
    let mut world = World::new(direction, Script::default());
    let mut executor = Executor::new(plan(direction), 0).unwrap();
    let mut out = executor.step(&world.inputs(), &mut world.events);
    for _ in 0..at {
        world.apply(&out);
        world.advance();
        let inputs = world.inputs();
        out = executor.step(&inputs, &mut world.events);
        if executor.is_over() {
            return None;
        }
    }
    world.apply(&out);
    world.advance();
    world.mode = mode;
    let inputs = world.inputs();
    let handing_over = hands_over(direction, &out, &inputs);
    let first = executor.step(&inputs, &mut world.events);
    Some(Turned {
        world,
        executor,
        first,
        handing_over,
    })
}

/// Goes on from `turned` with the switch as it is for [`AWAY_MS`], then on automatic to
/// the end of the run.
fn back_later(turned: &mut Turned) {
    let world = &mut turned.world;
    world.apply(&turned.first);
    let until = world.now + AWAY_MS;
    while world.now < until && !turned.executor.is_over() {
        world.advance();
        let inputs = world.inputs();
        let out = turned.executor.step(&inputs, &mut world.events);
        world.apply(&out);
    }
    assert_eq!(world.outs_off_automatic, 0, "no undocking off automatic");
    world.mode = Mode::Automatic;
    world.advance();
    let limit = world.now + HOUR;
    world.run(&mut turned.executor, limit);
}

/// Whether any step timed out.
fn timed_out(world: &World) -> bool {
    world.events.iter().any(|e| matches!(e, Event::TimedOut(_)))
}

/// A person turning the switch while the payload changes hands is an operating error:
/// on that very cycle the robot tells its device to stop and raises its error signal
/// over the lines it holds, and the run ends as one that failed during the transfer.
/// Before and after it the run waits for automatic and goes on, no step timing out.
#[test]
fn a_person_taking_the_robot_over_stops_a_transfer_and_only_delays_the_rest() {
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut seen = [0, 0];
        for at in 0.. {
            let Some(mut run) = turned(direction, Mode::People, at) else {
                break;
            };
            seen[usize::from(run.handing_over)] += 1;
            let told = format!("{direction:?}, turned at cycle {at}");
            if !run.handing_over {
                back_later(&mut run);
                assert_eq!(run.world.finished(), Some(Ok(())), "{told}");
                assert!(!timed_out(&run.world), "{told}: {:?}", run.world.events);
                continue;
            }
            let failure = run.world.finished().expect(&told).expect_err(&told);
            assert_eq!(
                (failure.phase, failure.cause),
                (Phase::During, Cause::RobotAction),
                "{told}"
            );
            let faults = run.world.events.iter();
            let faults = faults.filter(|e| matches!(e, Event::TransferFault(_)));
            assert_eq!(faults.count(), 1, "{told}");
            assert!(
                run.first
                    .transfer
                    .is_none_or(|order| order.kind == TransferCommand::Stop),
                "{told}: the device is told to stop"
            );
            assert_eq!(run.first.lines & R_ERROR, R_ERROR, "{told}");
            assert_ne!(run.first.lines & !R_ERROR, 0, "{told}: its lines are held");
            assert!(run.first.peer.is_some(), "{told}");
        }
        assert!(seen.iter().all(|n| *n > 5), "{direction:?}: {seen:?}");
    }
}

/// A switch that cannot be read is nobody's hand on the robot: a transfer under way
/// goes on to its end, and only the robot's drives wait until it reads automatic.
#[test]
fn a_switch_no_longer_read_lets_a_transfer_end_and_holds_the_drives() {
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut handed = 0;
        for at in 0.. {
            let Some(mut run) = turned(direction, Mode::Unknown, at) else {
                break;
            };
            let told = format!("{direction:?}, lost at cycle {at}");
            let docked = run.first.step.is_some_and(|step| step > 3);
            let unmoved = run.world.on_equipment;
            back_later_checking(&mut run, |world| {
                let moved = world.on_equipment != unmoved;
                assert!(docked || !moved, "{told}: no transfer begins");
            });
            handed += u32::from(run.handing_over);
            assert_eq!(run.world.finished(), Some(Ok(())), "{told}");
            assert!(!timed_out(&run.world), "{told}: {:?}", run.world.events);
        }
        assert!(handed > 5, "{direction:?}: {handed}");
    }
}

/// As [`back_later`], with `check` made once the switch has been away.
fn back_later_checking(turned: &mut Turned, check: impl Fn(&World)) {
    let world = &mut turned.world;
    world.apply(&turned.first);
    let until = world.now + AWAY_MS;
    while world.now < until && !turned.executor.is_over() {
        world.advance();
        let inputs = world.inputs();
        let out = turned.executor.step(&inputs, &mut world.events);
        assert_eq!(out.lines & R_ERROR, 0, "no error of the robot's own");
        world.apply(&out);
    }
    check(world);
    assert_eq!(world.outs_off_automatic, 0, "no undocking off automatic");
    world.mode = Mode::Automatic;
    world.advance();
    let limit = world.now + HOUR;
    world.run(&mut turned.executor, limit);
}

/// Runs a pick until its device has run and failed with both load sensors at their start,
/// and the cycle that takes the failure up: the run settles, the device stopped.
fn settling() -> (World, Executor) {
    let mut world = World::new(Direction::Receive, Script::default());
    let mut executor = Executor::new(receive_plan(0), 0).unwrap();
    let running = |world: &World| {
        world
            .transfer_report
            .is_some_and(|r| r.progress == Progress::Running)
    };
    while !running(&world) {
        let inputs = world.inputs();
        let out = executor.step(&inputs, &mut world.events);
        world.apply(&out);
        world.advance();
    }
    let inputs = world.inputs();
    executor.step(&inputs, &mut world.events);
    world.moving = None;
    world.transfer_report.as_mut().unwrap().progress = FAILED;
    let inputs = world.inputs();
    let out = executor.step(&inputs, &mut world.events);
    assert_eq!(out.transfer.unwrap().kind, TransferCommand::Stop);
    assert_eq!(world.finished(), None, "it waits for the sensors");
    world.apply(&out);
    world.advance();
    (world, executor)
}

/// A person turning the switch while the run settles after its device failed is a hand on
/// a transfer all the same: whether the payload has moved is not known yet, and the
/// equipment still sees the robot's lines up. A switch that cannot be read lets the wait
/// end, and the robot backs out once it is on automatic.
#[test]
fn a_person_taking_the_robot_over_as_a_transfer_settles_ends_it_under_the_error_signal() {
    let (mut world, mut executor) = settling();
    world.mode = Mode::People;
    let inputs = world.inputs();
    let out = executor.step(&inputs, &mut world.events);
    assert_eq!(out.lines & R_ERROR, R_ERROR, "at once");
    let failure = world.finished().expect("the run ends").unwrap_err();
    assert_eq!(
        (failure.phase, failure.cause),
        (Phase::During, Cause::RobotAction)
    );
    assert!(out.drive.is_none_or(|order| order.kind == DriveTo::Dock));

    let (mut world, mut executor) = settling();
    world.mode = Mode::Unknown;
    for _ in 0..AWAY_MS / TICK_MS {
        let inputs = world.inputs();
        let out = executor.step(&inputs, &mut world.events);
        assert_eq!(out.lines & R_ERROR, 0);
        world.apply(&out);
        world.advance();
    }
    assert_eq!(world.finished(), None);
    world.mode = Mode::Automatic;
    let limit = world.now + HOUR;
    world.run(&mut executor, limit);
    assert_eq!(world.finished().unwrap().unwrap_err().phase, Phase::Before);
}

/// A robot that has to back out of a docking that failed waits for automatic too, its
/// lines held, and backs out then: refused the drive, it would stand in the dock for
/// people though nothing is wrong with it.
#[test]
fn backing_out_waits_for_automatic() {
    for mode in [Mode::People, Mode::Unknown] {
        let script = Script {
            first_dock_off: true,
            ..Script::default()
        };
        let mut world = World::new(Direction::Receive, script);
        let mut executor = Executor::new(receive_plan(0), 0).unwrap();
        while world.docks == 0 {
            let inputs = world.inputs();
            let out = executor.step(&inputs, &mut world.events);
            world.apply(&out);
            world.advance();
        }
        world.mode = mode;
        let mut lines = 0;
        for _ in 0..AWAY_MS / TICK_MS {
            let inputs = world.inputs();
            let out = executor.step(&inputs, &mut world.events);
            world.apply(&out);
            world.advance();
            lines = out.lines;
        }
        assert_eq!(world.finished(), None, "{mode:?}: it waits");
        assert_ne!(lines, 0, "{mode:?}: its lines are held");
        world.mode = Mode::Automatic;
        let limit = world.now + HOUR;
        let out = world.run(&mut executor, limit);
        let failure = world.finished().unwrap().unwrap_err();
        assert_eq!(failure.cause, Cause::PoseTolerance, "{mode:?}");
        assert!(!timed_out(&world), "{mode:?}: {:?}", world.events);
        assert_eq!(
            (out.peer, out.lines),
            (None, 0),
            "{mode:?}: out, lines down"
        );
    }
}
