//! Transfers on a robot whose operating switch leaves automatic on the way, turned by
//! a person or no longer read. The switch is turned at every cycle of a run in turn, so
//! no moment of it is left out.

use super::{HOUR, MAT, R_ERROR, Script, TICK_MS, World, deliver_plan, receive_plan};
use crate::executor::{
    ActionFailure, Cause, DriveTo, Event, Executor, Inputs, MOVE_SETTLE_MS, Mode, Outputs, Phase,
    Progress, TransferCommand,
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

/// A run whose payload has arrived and whose robot people have had since, back on automatic
/// with the inputs as `with` leaves them: its end, and how long after it was given back.
fn given_back(
    direction: Direction,
    with: impl Fn(u64, &mut Inputs),
) -> (Option<Result<(), Cause>>, u64) {
    let mut world = World::new(direction, Script::default());
    let mut executor = Executor::new(plan(direction), 0).unwrap();
    let mut out = executor.step(&world.inputs(), &mut world.events);
    let mut cycle = |world: &mut World, with: &dyn Fn(&mut Inputs)| {
        world.apply(&out);
        world.advance();
        let mut inputs = world.inputs();
        with(&mut inputs);
        out = executor.step(&inputs, &mut world.events);
        (out.step, executor.is_over())
    };
    // The step that tells the equipment that the transfer is done.
    while cycle(&mut world, &|_| {}).0 != Some(7) {}
    world.mode = Mode::People;
    for _ in 0..10 {
        cycle(&mut world, &|_| {});
    }
    world.mode = Mode::Automatic;
    let back = world.now;
    while world.now < back + HOUR {
        let since = world.now - back;
        if cycle(&mut world, &|inputs| with(since, inputs)).1 {
            break;
        }
    }
    let ended = world.finished().map(|end| end.map_err(|f| f.cause));
    (ended, world.now - back)
}

/// Shows the port's material signal as `on`.
fn port_reads(inputs: &mut Inputs, on: bool) {
    let sample = inputs.pio.as_mut().expect("the link is up");
    sample.inputs = if on {
        sample.inputs | MAT
    } else {
        sample.inputs & !MAT
    };
}

/// Given back with its payload where it was before the transfer, the robot says so at once,
/// by its own sensor: the equipment does not let it go, and would have it wait the step out.
/// So it does by the port's signal alone, once that has stood long enough to be believed.
#[test]
fn a_payload_put_back_is_told_as_the_robot_is_given_back() {
    let astray = Some(Err(Cause::LoadMismatch));
    for direction in [Direction::Receive, Direction::Deliver] {
        let before = direction == Direction::Deliver;
        let (ended, after) = given_back(direction, |_, inputs| {
            inputs.own_load = Some(before);
            port_reads(inputs, !before);
        });
        assert_eq!(ended, astray, "{direction:?}");
        assert!(after <= 2 * TICK_MS, "{direction:?}: {after} ms after");
    }
    for own_load in [None, Some(true)] {
        let (ended, after) = given_back(Direction::Receive, |_, inputs| {
            inputs.own_load = own_load;
            port_reads(inputs, true);
        });
        assert_eq!(ended, astray, "the robot reads {own_load:?}");
        assert!(after >= MOVE_SETTLE_MS, "{own_load:?}: {after} ms after");
        assert!(after < 2 * MOVE_SETTLE_MS, "{own_load:?}: {after} ms after");
    }
}

/// Given back with nothing touched, the robot goes on though the port's material signal is
/// slow to go off, or comes back for a moment.
#[test]
fn a_slow_material_signal_is_no_payload_put_back() {
    let slow = |since: u64| since < MOVE_SETTLE_MS - 100;
    let again = |since: u64| !(600..700).contains(&since) && since < 1_500;
    for (told, on) in [("slow", &slow as &dyn Fn(u64) -> bool), ("again", &again)] {
        let (ended, _) = given_back(Direction::Receive, |since, inputs| {
            if on(since) {
                port_reads(inputs, true);
            }
        });
        assert_eq!(ended, Some(Ok(())), "{told}");
    }
}

/// `plan` for equipment whose transfers a person may finish by hand.
fn waiting_plan(direction: Direction) -> Plan {
    Plan {
        waits_for_people: true,
        ..plan(direction)
    }
}

/// What the person leaves of the payload when the robot is back on automatic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Left {
    /// Moved all the way.
    Moved,
    /// Where they found it, before the robot's device moved any of it.
    Untouched,
    /// Off the one side and not whole on the other: the robot's sensor cannot tell.
    Halfway,
    /// Moved, the device not where a transfer leaves it.
    DeviceElsewhere,
}

/// A transfer whose device runs as a person turns the switch, and how it went on.
struct ByHand {
    world: World,
    executor: Executor,
    out: Outputs,
}

impl ByHand {
    /// Runs until the device moves the payload, and turns the switch then.
    fn begun(plan: Plan) -> Self {
        let mut world = World::new(plan.direction.unwrap(), Script::default());
        let mut executor = Executor::new(plan, 0).unwrap();
        let mut out = executor.step(&world.inputs(), &mut world.events);
        while world.moving.is_none() {
            world.apply(&out);
            world.advance();
            let inputs = world.inputs();
            out = executor.step(&inputs, &mut world.events);
            assert!(!executor.is_over(), "{:?}", world.events);
        }
        world.mode = Mode::People;
        let mut run = Self {
            world,
            executor,
            out,
        };
        run.cycle(|_| {});
        run
    }

    /// One cycle, `with` the inputs changed.
    fn cycle(&mut self, with: impl Fn(&mut Inputs)) {
        self.world.apply(&self.out);
        self.world.advance();
        let mut inputs = self.world.inputs();
        with(&mut inputs);
        self.out = self.executor.step(&inputs, &mut self.world.events);
    }

    /// The person leaves the payload as `left` says and turns the switch back.
    fn back(&mut self, left: Left) {
        if left != Left::Untouched {
            self.world.on_equipment = !self.world.on_equipment;
        }
        self.world.mode = Mode::Automatic;
        self.cycle(|inputs| match left {
            Left::Halfway => inputs.own_load = None,
            Left::DeviceElsewhere => inputs.device_at_goal = false,
            Left::Moved | Left::Untouched => {}
        });
    }

    /// The failure the run ended with, its error signal up over its lines.
    fn ended_by_people(&self) -> bool {
        let failure = self.world.finished().and_then(Result::err);
        failure.is_some_and(|f| (f.phase, f.cause) == (Phase::During, Cause::RobotAction))
            && self.out.lines & R_ERROR != 0
            && self.out.lines & !R_ERROR != 0
    }
}

/// Where the protocol lets a person finish a transfer by hand, the robot stops its device
/// and holds its lines with no error signal. Back on automatic with the payload moved it
/// goes on to the end, its device not run again.
#[test]
fn a_transfer_a_person_finishes_by_hand_goes_on_from_there() {
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut run = ByHand::begun(waiting_plan(direction));
        let held = run.out.lines;
        for _ in 0..10 {
            let kind = run.out.transfer.unwrap().kind;
            assert_eq!(kind, TransferCommand::Stop, "{direction:?}");
            assert_eq!(run.out.lines, held, "{direction:?}: as they were");
            assert_eq!(run.out.lines & R_ERROR, 0, "{direction:?}");
            assert!(
                run.out.transferring,
                "{direction:?}: its link is watched on"
            );
            assert_eq!(run.world.finished(), None, "{direction:?}");
            run.cycle(|_| {});
        }
        run.back(Left::Moved);
        assert_eq!(run.world.finished(), None, "{direction:?}");
        let mut world = run.world;
        let limit = world.now + HOUR;
        let out = world.run(&mut run.executor, limit);
        assert_eq!(world.finished(), Some(Ok(())), "{direction:?}");
        assert_eq!(world.own_load(), direction == Direction::Receive);
        assert_eq!(out.transfer.map(|o| o.kind), Some(TransferCommand::Stop));
        assert!(!timed_out(&world));
    }
}

/// Anything but a payload moved all the way ends the run as an operating error as the
/// switch turns back, and the switch no longer read keeps it waiting.
#[test]
fn a_transfer_left_short_by_hand_is_an_error() {
    for direction in [Direction::Receive, Direction::Deliver] {
        for left in [Left::Untouched, Left::Halfway, Left::DeviceElsewhere] {
            let mut run = ByHand::begun(waiting_plan(direction));
            run.world.mode = Mode::Unknown;
            run.cycle(|_| {});
            assert_eq!(run.world.finished(), None, "{direction:?}: not back yet");
            run.back(left);
            assert!(run.ended_by_people(), "{direction:?}, {left:?}");
        }
    }
}

/// The payload a person moved counts for as long as the robot's sensors read it there. The
/// switch turned again before the equipment has seen it, and the payload carried off or the
/// device moved, the run waits for them again and does not end as done. Turned with nothing
/// touched, it goes on to its end.
#[test]
fn a_payload_moved_by_hand_and_taken_off_again_is_not_handed_over() {
    for direction in [Direction::Receive, Direction::Deliver] {
        for left in [Left::Moved, Left::Untouched, Left::DeviceElsewhere] {
            let told = format!("{direction:?}, {left:?}");
            let mut run = ByHand::begun(waiting_plan(direction));
            let before = run.world.equipment();
            let unseen = |inputs: &mut Inputs| inputs.pio.as_mut().unwrap().inputs = before;
            run.world.on_equipment = !run.world.on_equipment;
            run.world.mode = Mode::Automatic;
            for _ in 0..3 {
                run.cycle(unseen);
                assert_eq!(run.world.finished(), None, "{told}: counted as moved");
            }

            run.world.mode = Mode::People;
            let now = |inputs: &mut Inputs| match left {
                Left::Untouched => inputs.own_load = Some(direction == Direction::Deliver),
                Left::DeviceElsewhere => inputs.device_at_goal = false,
                Left::Moved | Left::Halfway => {}
            };
            for _ in 0..5 {
                run.cycle(now);
                assert_eq!(run.world.finished(), None, "{told}");
            }
            run.world.mode = Mode::Automatic;
            let limit = run.world.now + HOUR;
            while !run.executor.is_over() && run.world.now < limit {
                run.cycle(now);
            }
            if left == Left::Moved {
                assert_eq!(run.world.finished(), Some(Ok(())), "{told}");
            } else {
                assert!(run.ended_by_people(), "{told}: {:?}", run.world.finished());
            }
        }
    }
}

/// Taken over again before the equipment was told that the payload arrived, the robot
/// tells it nothing more while people have it, the payload where it belongs or not, and
/// goes on once it is back on automatic.
#[test]
fn a_robot_taken_over_again_tells_the_equipment_nothing_meanwhile() {
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut run = ByHand::begun(waiting_plan(direction));
        let before = run.world.equipment();
        run.world.on_equipment = !run.world.on_equipment;
        run.world.mode = Mode::Automatic;
        for _ in 0..3 {
            run.cycle(|inputs| inputs.pio.as_mut().unwrap().inputs = before);
        }
        let held = run.out.lines;

        run.world.mode = Mode::People;
        for _ in 0..10 {
            run.cycle(|_| {});
            assert_eq!(run.out.lines, held, "{direction:?}: as they were");
            assert_eq!(run.world.finished(), None, "{direction:?}");
        }
        run.world.mode = Mode::Automatic;
        let mut world = run.world;
        let limit = world.now + HOUR;
        world.run(&mut run.executor, limit);
        assert_eq!(world.finished(), Some(Ok(())), "{direction:?}");
        assert!(!timed_out(&world), "{direction:?}");
    }
}

/// The person has the time of the step the robot is in and no more. The equipment's error
/// ends the run at once, and an emergency stop raises the robot's own as ever.
#[test]
fn a_person_moving_the_payload_has_the_steps_time() {
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut run = ByHand::begun(waiting_plan(direction));
        let step = usize::from(run.out.step.unwrap());
        let ends = run.world.now + plan(direction).steps[step].timeout_ms;
        while run.world.now + 5 * TICK_MS < ends {
            run.cycle(|_| {});
            assert_eq!(run.world.finished(), None, "{direction:?}");
        }
        while run.world.now < ends + TICK_MS {
            run.cycle(|_| {});
        }
        assert!(run.ended_by_people(), "{direction:?}");
        assert!(timed_out(&run.world), "{direction:?}");

        let mut run = ByHand::begun(waiting_plan(direction));
        run.cycle(|inputs| inputs.pio.as_mut().unwrap().inputs |= super::E_ERROR);
        let failure = run.world.finished().unwrap().unwrap_err();
        assert_eq!(
            (failure.phase, failure.cause),
            (Phase::During, Cause::Interlock)
        );

        let mut run = ByHand::begun(waiting_plan(direction));
        run.world.estop = true;
        run.cycle(|_| {});
        assert_eq!(run.out.lines & R_ERROR, R_ERROR, "{direction:?}");
    }
}

/// Whatever moment the switch is turned at, a run that waits for people either goes on to
/// its end or fails as one during the transfer: it never drives out with the payload
/// between the two, nor runs its device again.
#[test]
fn a_switch_turned_at_any_moment_leaves_no_transfer_half_done() {
    for direction in [Direction::Receive, Direction::Deliver] {
        let mut done = 0;
        for at in 0.. {
            let mut world = World::new(direction, Script::default());
            let mut executor = Executor::new(waiting_plan(direction), 0).unwrap();
            let mut out = executor.step(&world.inputs(), &mut world.events);
            for _ in 0..at {
                world.apply(&out);
                world.advance();
                let inputs = world.inputs();
                out = executor.step(&inputs, &mut world.events);
            }
            if executor.is_over() {
                break;
            }
            let handing_over = hands_over(direction, &out, &world.inputs());
            let mut run = ByHand {
                world,
                executor,
                out,
            };
            run.world.mode = Mode::People;
            for _ in 0..5 {
                run.cycle(|_| {});
            }
            if handing_over {
                run.world.on_equipment = direction == Direction::Deliver;
            }
            run.world.mode = Mode::Automatic;
            let mut runs = 0;
            let mut last = run.out.transfer.map(|o| o.id);
            let limit = run.world.now + HOUR;
            while !run.executor.is_over() && run.world.now < limit {
                run.cycle(|_| {});
                if let Some(order) = run.out.transfer
                    && last.replace(order.id) != Some(order.id)
                {
                    runs += u32::from(order.kind == TransferCommand::Run);
                }
            }
            let told = format!(
                "{direction:?}, turned at cycle {at}: {:?}",
                run.world.events
            );
            match run.world.finished().expect(&told) {
                Ok(()) => {
                    assert_eq!(
                        run.world.own_load(),
                        direction == Direction::Receive,
                        "{told}"
                    );
                    done += u32::from(handing_over);
                }
                Err(failure) => assert_eq!(failure.phase, Phase::During, "{told}"),
            }
            assert!(!handing_over || runs == 0, "{told}: run again");
        }
        assert!(done > 3, "{direction:?}: {done}");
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
