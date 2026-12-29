//! A pick or drop that another follows in the dock: the one before leaves the robot docked,
//! and the next starts where it stands.

use super::*;

/// How long people keep the robot, in ms: longer than any step may take.
const AWAY_MS: u64 = 1_800_000;

/// Runs `executor` in `world` to its end and returns the drives it ordered, with what the run
/// showed last.
fn drives(world: &mut World, executor: &mut Executor) -> (Vec<DriveTo>, Outputs) {
    let (mut drives, mut last, mut shown) = (Vec::new(), 0, None);
    while !executor.is_over() {
        assert!(world.now < HOUR, "the run never ended");
        let inputs = world.inputs();
        let out = executor.step(&inputs, &mut world.events);
        if let Some(order) = out.drive
            && order.id != last
        {
            last = order.id;
            drives.push(order.kind);
        }
        world.apply(&out);
        world.advance();
        shown = Some(out);
    }
    (drives, shown.expect("a cycle"))
}

fn both() -> [(Plan, Direction); 2] {
    [
        (receive_plan(3), Direction::Receive),
        (deliver_plan(), Direction::Deliver),
    ]
}

/// Told to stay, the robot runs every step of the protocol and ends with its lines down, the
/// drive out alone left out.
#[test]
fn a_run_that_stays_docked_leaves_only_the_drive_out() {
    for (plan, direction) in both() {
        let mut world = World::new(direction, Script::default());
        let mut executor = Executor::new(plan, 0).unwrap();
        executor.stay_docked();
        let (drives, out) = drives(&mut world, &mut executor);
        assert_eq!(world.finished(), Some(Ok(())), "{direction:?}");
        assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());
        assert_eq!(drives, [DriveTo::Dock], "{direction:?}");
        assert_eq!(out.lines, 0, "{direction:?}");
    }
}

/// One whose robot leaves the work while it still waits for the equipment ends at once where
/// the robot stands, as one that was to come out of the dock first does.
#[test]
fn a_run_begun_docked_that_is_left_while_it_links_up_ends_there() {
    let mut world = World::new(Direction::Receive, Script::default());
    world.link = false;
    let mut executor = Executor::new(receive_plan(3), 0).unwrap();
    executor.start_docked();
    executor.step(&world.inputs(), &mut world.events);
    assert!(!executor.is_over());
    executor.leave();
    let out = executor.step(&world.inputs(), &mut world.events);
    assert!(executor.is_over(), "at once");
    assert_eq!(out.drive, None);
}

/// One that fails before its payload moves comes out all the same, as nothing follows it.
#[test]
fn a_run_told_to_stay_that_fails_comes_out() {
    // With no equipment heard at all, and with one that does not answer.
    for (start_docked, link) in [(false, false), (true, false), (false, true), (true, true)] {
        let script = Script {
            never_ready: true,
            ..Script::default()
        };
        let mut world = World::new(Direction::Receive, script);
        world.link = link;
        let mut executor = Executor::new(receive_plan(0), 0).unwrap();
        executor.stay_docked();
        if start_docked {
            executor.start_docked();
        }
        let (drives, _) = drives(&mut world, &mut executor);
        let failure = world.finished().unwrap().unwrap_err();
        assert_eq!(failure.phase, Phase::Before, "{start_docked} {link}");
        assert!(!executor.is_halted());
        // One that never went in has nothing to come out of.
        let out = [DriveTo::EntryNode];
        let expected = if start_docked { &out[..] } else { &[] };
        assert_eq!(drives, expected, "{start_docked} {link}");
    }
}

/// People who take the robot over once the payload has arrived may move it. One that is to
/// stay docked ends its work only once it is back on automatic and has seen it in place.
#[test]
fn a_run_that_stays_docked_ends_only_once_people_gave_the_robot_back() {
    for (plan, direction) in both() {
        for (then, put_back) in [
            (Mode::People, false),
            (Mode::People, true),
            (Mode::Unknown, true),
        ] {
            let case = format!("{direction:?}, then {then:?}, put back {put_back}");
            let mut world = World::new(direction, Script::default());
            let mut executor = Executor::new(plan.clone(), 0).unwrap();
            executor.stay_docked();
            let cycle = |world: &mut World, executor: &mut Executor, moved: bool| {
                let mut inputs = world.inputs();
                if moved {
                    inputs.own_load = inputs.own_load.map(|loaded| !loaded);
                }
                let out = executor.step(&inputs, &mut world.events);
                world.apply(&out);
                world.advance();
            };
            while !executor.landed() {
                assert!(world.now < HOUR, "{case}");
                cycle(&mut world, &mut executor, false);
            }
            world.mode = Mode::People;
            cycle(&mut world, &mut executor, put_back);
            world.mode = then;
            for _ in 0..AWAY_MS / TICK_MS {
                cycle(&mut world, &mut executor, put_back);
            }
            assert_eq!(world.finished(), None, "{case}: not while they have it");
            world.mode = Mode::Automatic;
            let until = world.now + HOUR;
            while !executor.is_over() {
                assert!(world.now < until, "{case}: it never ended");
                cycle(&mut world, &mut executor, put_back);
            }
            let ended = world.finished().unwrap().map_err(|failure| failure.cause);
            let astray = Err(Cause::LoadMismatch);
            assert_eq!(ended, if put_back { astray } else { Ok(()) }, "{case}");
        }
    }
}

/// Let go by the equipment and still docked, the robot runs its last steps: people who take it
/// over there may move its payload as well, and are waited for.
#[test]
fn people_who_have_the_robot_on_its_last_steps_are_waited_for_too() {
    for (plan, direction) in both() {
        for put_back in [false, true] {
            let case = format!("{direction:?}, put back {put_back}");
            let mut world = World::new(direction, Script::default());
            let mut executor = Executor::new(plan.clone(), 0).unwrap();
            executor.stay_docked();
            let cycle = |world: &mut World, executor: &mut Executor, moved: bool| {
                let mut inputs = world.inputs();
                if moved {
                    inputs.own_load = inputs.own_load.map(|loaded| !loaded);
                }
                let out = executor.step(&inputs, &mut world.events);
                world.apply(&out);
                world.advance();
            };
            while !world.entered().contains(&9) {
                assert!(world.now < HOUR, "{case}");
                cycle(&mut world, &mut executor, false);
            }
            world.mode = Mode::People;
            for _ in 0..AWAY_MS / TICK_MS {
                cycle(&mut world, &mut executor, put_back);
            }
            assert_eq!(world.finished(), None, "{case}: not while they have it");
            world.mode = Mode::Automatic;
            let until = world.now + HOUR;
            while !executor.is_over() {
                assert!(world.now < until, "{case}: it never ended");
                cycle(&mut world, &mut executor, put_back);
            }
            let ended = world.finished().unwrap().map_err(|failure| failure.cause);
            let astray = Err(Cause::LoadMismatch);
            assert_eq!(ended, if put_back { astray } else { Ok(()) }, "{case}");
        }
    }
}
