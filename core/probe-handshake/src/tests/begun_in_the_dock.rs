//! A pick or drop begun with the robot docked: it comes out to the entry node first and
//! starts from step 1, unless a load sensor sees the payload astray.

use super::*;

/// Runs `plan` begun in the dock in `world` and returns the last outputs.
fn begun_docked(world: &mut World, plan: Plan) -> Outputs {
    let mut executor = Executor::new(plan, 0).unwrap();
    executor.come_out_first();
    world.run(&mut executor, HOUR)
}

/// The drives a run orders before its first step, and the lines it shows meanwhile.
fn before_the_first_step(plan: Plan, direction: Direction) -> (Vec<DriveTo>, Vec<u8>) {
    let mut world = World::new(direction, Script::default());
    let mut executor = Executor::new(plan, 0).unwrap();
    executor.come_out_first();
    let (mut drives, mut lines) = (Vec::new(), Vec::new());
    let mut last = 0;
    while world.entered().is_empty() {
        assert!(world.now < HOUR, "the first step never began");
        let inputs = world.inputs();
        let out = executor.step(&inputs, &mut world.events);
        if let Some(order) = out.drive
            && order.id != last
        {
            last = order.id;
            drives.push(order.kind);
        }
        lines.push(out.lines);
        world.apply(&out);
        world.advance();
    }
    (drives, lines)
}

#[test]
fn a_run_begun_in_the_dock_drives_out_with_its_lines_down_and_then_starts() {
    for (plan, direction) in [
        (receive_plan(0), Direction::Receive),
        (deliver_plan(), Direction::Deliver),
    ] {
        let (drives, lines) = before_the_first_step(plan.clone(), direction);
        assert_eq!(drives, [DriveTo::EntryNode], "{direction:?}");
        assert!(lines.iter().all(|&l| l == 0), "{direction:?}: {lines:?}");

        let mut world = World::new(direction, Script::default());
        begun_docked(&mut world, plan);
        assert_eq!(world.finished(), Some(Ok(())), "{direction:?}");
        assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());
    }
}

/// A payload neither sensor sees, or both do, may hang between the two: the robot orders
/// nothing and stands where it is, whichever way the payload was to go.
#[test]
fn a_payload_astray_keeps_the_robot_in_the_dock() {
    for (plan, direction) in [
        (receive_plan(3), Direction::Receive),
        (deliver_plan(), Direction::Deliver),
    ] {
        for seen in [false, true] {
            let mut world = World::new(direction, Script::default());
            let mut executor = Executor::new(plan.clone(), 0).unwrap();
            executor.come_out_first();
            let mut out = None;
            while !executor.is_over() {
                assert!(world.now < HOUR);
                world.on_equipment = seen;
                let mut inputs = world.inputs();
                inputs.own_load = Some(seen);
                let step = executor.step(&inputs, &mut world.events);
                assert_eq!((step.drive, step.transfer), (None, None), "{seen}");
                out = Some(step);
                world.apply(&step);
                world.advance();
            }
            let failure = world.finished().unwrap().unwrap_err();
            assert_eq!(
                (failure.phase, failure.cause, failure.payload),
                (Phase::During, Cause::LoadMismatch, Payload::Unknown),
                "{direction:?}, both sensors reading {seen}"
            );
            assert!(world.events.contains(&Event::PayloadAstray));
            assert_eq!(out.unwrap().lines, R_ERROR);
        }
    }
}

/// A payload that may hang there for all the robot knows keeps it in the dock just as well,
/// though every sensor it reads is as before the transfer: its device is not put back
/// either, and one on its way back is no reason to go on once a sensor falls silent.
#[test]
fn a_robot_held_in_the_dock_does_not_come_out() {
    for from_the_start in [true, false] {
        let mut world = World::new(Direction::Receive, Script::default());
        let mut executor = Executor::new(receive_plan(3), 0).unwrap();
        executor.come_out_first();
        executor.hold_in_dock(from_the_start);
        let mut homes = false;
        while !executor.is_over() {
            assert!(world.now < HOUR);
            let step = executor.step(&world.inputs(), &mut world.events);
            assert_eq!(step.drive, None);
            homes |= step.transfer.is_some();
            executor.hold_in_dock(from_the_start || homes);
            world.apply(&step);
            world.advance();
        }
        assert_eq!(homes, !from_the_start);
        let failure = world.finished().unwrap().unwrap_err();
        assert_eq!(
            (failure.phase, failure.cause, failure.payload),
            (Phase::During, Cause::LoadMismatch, Payload::Unknown)
        );
        assert!(world.events.contains(&Event::PayloadAstray));
    }
}

/// The transfer device is put back before the robot drives; one that does not get there
/// keeps the robot in the dock.
#[test]
fn a_device_that_does_not_get_back_keeps_the_robot_in_the_dock() {
    let mut world = World::new(Direction::Receive, Script::default());
    let mut executor = Executor::new(receive_plan(3), 0).unwrap();
    executor.come_out_first();
    while !executor.is_over() {
        assert!(world.now < HOUR);
        let inputs = world.inputs();
        let out = executor.step(&inputs, &mut world.events);
        assert_eq!(out.drive, None);
        world.transfer_report = out.transfer.map(|order| {
            assert_eq!(order.kind, TransferCommand::Home);
            Report {
                id: order.id,
                progress: Progress::Failed(ActionFailure::LiftHeight),
            }
        });
        world.robot_lines = out.lines;
        world.now += TICK_MS;
    }
    let failure = world.finished().unwrap().unwrap_err();
    assert_eq!(
        (failure.phase, failure.cause),
        (Phase::Before, Cause::LiftHeight)
    );
}

/// People taking the robot over as its device goes back have the device: it is told to
/// stop. The robot looks at the payload again once it is back on automatic.
#[test]
fn people_taking_the_robot_over_stop_the_device_and_the_robot_looks_again() {
    let mut world = World::new(Direction::Receive, Script::default());
    let mut executor = Executor::new(receive_plan(0), 0).unwrap();
    executor.come_out_first();
    let mut kinds = Vec::new();
    let mut taken_at = None;
    while world.entered().is_empty() {
        assert!(world.now < HOUR);
        let mut inputs = world.inputs();
        inputs.mode = match taken_at {
            Some(at) if world.now < at + 1_000 => Mode::People,
            _ => Mode::Automatic,
        };
        let out = executor.step(&inputs, &mut world.events);
        if let Some(order) = out.transfer
            && kinds.last() != Some(&order.kind)
        {
            kinds.push(order.kind);
        }
        if taken_at.is_none() && !kinds.is_empty() {
            // The device is still on its way back as they turn the switch.
            taken_at = Some(world.now + TICK_MS);
            world.robot_lines = out.lines;
        } else {
            world.apply(&out);
        }
        world.advance();
    }
    assert_eq!(
        kinds,
        [
            TransferCommand::Home,
            TransferCommand::Stop,
            TransferCommand::Home
        ]
    );
}
