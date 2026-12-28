//! A pick or drop finished from where its payload stopped, part way between the robot and
//! the equipment.

use super::*;

const WAYS: [Direction; 2] = [Direction::Receive, Direction::Deliver];

fn plan_of(direction: Direction, retries: u8) -> Plan {
    match direction {
        Direction::Receive => receive_plan(retries),
        Direction::Deliver => Plan {
            retries,
            ..deliver_plan()
        },
    }
}

fn from_midway(plan: Plan) -> Executor {
    let mut executor = Executor::new(plan, 0).unwrap();
    executor.finish_midway();
    executor
}

/// Runs `plan` from midway in `world`, `sees` changing what the robot senses each cycle;
/// returns every cycle's outputs.
fn run_seeing(
    world: &mut World,
    plan: Plan,
    sees: impl Fn(&World, &mut Inputs),
) -> (Vec<Outputs>, Executor) {
    let mut executor = from_midway(plan);
    let mut outputs = Vec::new();
    while !executor.is_over() {
        assert!(world.now < HOUR, "the run never ended");
        let mut inputs = world.inputs();
        sees(world, &mut inputs);
        let out = executor.step(&inputs, &mut world.events);
        outputs.push(out);
        world.apply(&out);
        world.advance();
    }
    (outputs, executor)
}

/// The robot runs every step and is told to dock, which one docked already does by staying;
/// the payload counts as moving from the first step until it has arrived.
#[test]
fn every_step_runs_with_the_payload_counted_as_moving_from_the_first() {
    for direction in WAYS {
        let mut world = World::new(direction, Script::default());
        let (outputs, _) = run_seeing(&mut world, plan_of(direction, 0), |_, _| {});

        assert_eq!(world.finished(), Some(Ok(())), "{direction:?}");
        assert_eq!(world.entered(), (0..=10).collect::<Vec<_>>());
        for out in &outputs {
            let before_its_end = out.step.is_some_and(|step| step < 7);
            assert_eq!(out.transferring, before_its_end, "{direction:?} {out:?}");
        }
    }
}

/// Where the protocol does not ask for the material before the transfer, a payload that both
/// sensors see or neither does is moved the rest of the way by the robot's device.
#[test]
fn a_payload_the_sensors_disagree_on_is_finished_where_the_protocol_lets_it() {
    for direction in WAYS {
        let mut plan = plan_of(direction, 0);
        for step in &mut plan.steps[..6] {
            step.must_on &= !MAT;
            step.must_off &= !MAT;
        }
        let mut world = World::new(direction, Script::default());
        let pick = direction == Direction::Receive;
        let (outputs, _) = run_seeing(&mut world, plan, |_, inputs| {
            let sample = inputs.pio.as_mut().unwrap();
            sample.inputs = if pick {
                sample.inputs & !MAT
            } else {
                sample.inputs | MAT
            };
        });

        assert_eq!(world.finished(), Some(Ok(())), "{direction:?}");
        let ran = |out: &Outputs| {
            out.transfer
                .is_some_and(|order| order.kind == TransferCommand::Run)
        };
        assert!(outputs.iter().any(ran), "{direction:?}");
    }
}

/// With no link the run never reports the payload moving, or the safety thread would stop
/// the robot for a link lost before there was one; it fails as during the transfer once the
/// first step's time is over.
#[test]
fn equipment_never_heard_fails_it_as_during_the_transfer() {
    for direction in WAYS {
        let mut world = World::new(direction, Script::default());
        world.link = false;
        let (outputs, _) = run_seeing(&mut world, plan_of(direction, 3), |_, _| {});

        let failure = world.finished().unwrap().unwrap_err();
        assert_eq!(
            (failure.phase, failure.cause, failure.step),
            (Phase::During, Cause::NoSignal, 0),
            "{direction:?}"
        );
        assert!(
            world
                .events
                .contains(&Event::TransferFault(Cause::NoSignal))
        );
        let (_, waiting) = outputs.split_last().unwrap();
        assert!(waiting.iter().all(|out| !out.transferring));
        assert!(world.entered().is_empty());
    }
}

/// Any failure is one during the transfer, though no sensor has left its start: the robot
/// holds its lines where it stands and tries nothing again.
#[test]
fn a_failure_holds_the_robot_there_and_is_not_retried() {
    for direction in WAYS {
        let script = Script {
            never_ready: true,
            ..Script::default()
        };
        let mut world = World::new(direction, script);
        let (outputs, _) = run_seeing(&mut world, plan_of(direction, 3), |_, _| {});

        let failure = world.finished().unwrap().unwrap_err();
        assert_eq!(
            (failure.phase, failure.step, failure.retries_used),
            (Phase::During, 2, 0),
            "{direction:?}"
        );
        assert!(matches!(
            world.events[..],
            [.., Event::TransferFault(_), Event::Finished(_)]
        ));
        let last = outputs.last().unwrap();
        let held = (VALID | R_ERROR, None);
        assert_eq!((last.lines, last.drive), held, "{direction:?}");
        assert!(last.transferring);
    }
}

/// The robot's device failing once it runs is one too, with no wait to see whether the
/// payload moved.
#[test]
fn a_device_that_fails_fails_it_at_once() {
    for direction in WAYS {
        let mut world = World::new(direction, Script::default());
        let (_, executor) = run_seeing(&mut world, plan_of(direction, 3), |_, inputs| {
            if let Some(report) = &mut inputs.transfer
                && report.progress == Progress::Running
            {
                report.progress = Progress::Failed(ActionFailure::Blocked);
            }
        });

        assert!(executor.is_over());
        let failure = world.finished().unwrap().unwrap_err();
        assert_eq!(
            (failure.phase, failure.cause),
            (Phase::During, Cause::RobotAction),
            "{direction:?}"
        );
        assert!(!world.entered().contains(&7));
    }
}

/// Simulated equipment moves a payload that stands part way itself once it comes to the
/// transfer, and none that does not.
#[test]
fn simulated_equipment_finishes_a_payload_that_stands_part_way() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::sim::FINISH_MS;

    for direction in WAYS {
        let plan = plan_of(direction, 0);
        for scenario in [Scenario::Midway, Scenario::Normal] {
            let before = direction == Direction::Receive;
            let material = Arc::new(AtomicBool::new(before));
            let mut equipment =
                SimEquipment::new(&plan, Arc::clone(&material)).with_scenario(scenario);
            for (step, now) in plan.steps[..=5].iter().zip((0..).step_by(100)) {
                equipment.respond_at(plan.to_lines(step.outputs), now);
            }
            let lines = plan.to_lines(plan.steps[5].outputs);
            equipment.respond_at(lines, 500 + FINISH_MS - 200);
            assert_eq!(material.load(Ordering::Acquire), before, "{direction:?}");
            equipment.respond_at(lines, 500 + FINISH_MS);
            assert_eq!(
                material.load(Ordering::Acquire) != before,
                scenario == Scenario::Midway,
                "{direction:?} {scenario:?}"
            );
        }
    }
}
