//! A drop a person says is done, against the load sensor of the robot: what it reads aboard was
//! not put down.

use super::super::refused_cancels::tests::{ORDER, Run, core_of};
use super::super::tests::{announcing, handshake_report, tick};
use super::super::{FleetCore, HoldError, HostOrderState, LadenCancel, RobotInput, Settlement};
use super::word_tests::{AND_AWAY, PICK_AND_DROP, completes, next, row, says, step, stopped_in};
use crate::deck::DeclaredSlot;
use crate::payload_fit::{Carrier, PayloadFacts};
use crate::payload_hold::PayloadFound::AtEquipment;
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::handover::features::PAYLOAD_SLOTS;
use probe_fleet_interface::{HANDSHAKE, SlotLoad};
use probe_host_interface::HostStepKind;

/// The clock moves on by a second a step, the tick's own time included.
const STEP_MS: u64 = 1_000;
/// Off the node of the drop, on the way from it.
const OUTSIDE: (f64, f64) = (15.0, 0.0);
/// At the node of the drop.
const AT_THE_DROP: (f64, f64) = (20.0, 0.0);

fn core() -> FleetCore {
    core_of(LadenCancel::RefuseContinue, true)
}

/// Lets `ms` go by, the robot's load sensor as `load` has it.
fn reads(run: &mut Run, ms: u64, load: Option<bool>) {
    for _ in 0..ms / STEP_MS {
        let on = STEP_MS - run.core.tick_interval_ms();
        run.core.clock.advance(on).expect("it runs");
        let input = RobotInput {
            reported_load: load,
            ..run.input()
        };
        tick(&mut run.core, &[input]);
    }
}

fn is_held(run: &Run) -> bool {
    !run.core.held().is_empty()
}

fn ended_as(run: &Run) -> Option<HostOrderState> {
    let told = run.host.status_of(ORDER);
    told.map(|told| told.state).filter(|state| state.is_final())
}

/// The drop failed on its way, and the work is held with the robot at the port.
fn failed_drop(steps: &[(HostStepKind, &str)]) -> Run {
    let mut run = Run::of(core(), steps);
    run.until("drop", 1);
    let (drop, _) = run.on.take().expect("on it");
    let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    run.fails(drop, HANDSHAKE, Some(report));
    run.tick();
    assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
    run
}

/// The payload is said to be at the equipment, and the robot is on its way out.
fn drives_off() -> Run {
    let mut run = failed_drop(&AND_AWAY);
    assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
    assert_eq!(next(&mut run).spec.task_type, "navigate");
    run
}

/// A payload the robot reads aboard is not at the equipment, wherever the robot stands and
/// whatever is left to do: nothing is changed. A robot that reads empty, or nothing, goes by
/// the person's word.
#[test]
fn a_payload_read_aboard_is_not_at_the_equipment_of_a_failed_drop() {
    for steps in [&PICK_AND_DROP[..], &AND_AWAY[..]] {
        for at in [AT_THE_DROP, OUTSIDE] {
            for (load, taken) in [(Some(true), false), (Some(false), true), (None, true)] {
                let mut run = failed_drop(steps);
                run.at = at;
                reads(&mut run, 2 * STEP_MS, load);
                let before = step(&run, "drop").clone();
                let said = says(&mut run, AtEquipment);
                if taken {
                    assert_eq!(said, Ok(run.robot), "{at:?}, {load:?}");
                    continue;
                }
                assert_eq!(said, Err(HoldError::PayloadReadAboard), "{at:?}");
                assert_eq!(step(&run, "drop"), &before);
                reads(&mut run, 2 * STEP_MS, load);
                assert!(is_held(&run));
                assert_eq!(ended_as(&run), None);
            }
        }
    }
}

/// What the robot reads as the person speaks counts, and not what it read before.
#[test]
fn the_sensor_is_asked_as_the_person_speaks() {
    for (before, now) in [(Some(false), Some(true)), (Some(true), Some(false))] {
        let mut run = failed_drop(&PICK_AND_DROP);
        reads(&mut run, 2 * STEP_MS, before);
        let mission = run.mission();
        let input = RobotInput {
            reported_load: now,
            ..run.input()
        };
        let said = run.core.resume_from(mission, Some(AtEquipment), &[input]);
        assert_eq!(said.is_ok(), now == Some(false), "{said:?}");
    }
}

/// A robot out of contact says nothing new, and what it read last stands until it is heard
/// again: a payload read aboard then has not been put down by the person's word either.
#[test]
fn what_a_robot_read_before_it_fell_silent_stands() {
    for (load, taken) in [(Some(true), false), (Some(false), true), (None, true)] {
        for asked_of_none in [false, true] {
            let mut run = failed_drop(&PICK_AND_DROP);
            reads(&mut run, 2 * STEP_MS, load);
            let silent = RobotInput {
                available: false,
                silent: true,
                reported_load: load,
                ..run.input()
            };
            tick(&mut run.core, std::slice::from_ref(&silent));
            let inputs = if asked_of_none {
                Vec::new()
            } else {
                vec![silent]
            };
            let mission = run.mission();
            let said = run.core.resume_from(mission, Some(AtEquipment), &inputs);
            let expected = if taken {
                Ok(run.robot)
            } else {
                Err(HoldError::PayloadReadAboard)
            };
            assert_eq!(said, expected, "{load:?}");
            assert_eq!(is_held(&run), !taken);
        }
    }
}

/// `input` of a robot with the slots A1 and A2, whose sensors read as `slots` has them.
fn by_slot(mut input: RobotInput, slots: [Option<bool>; 2]) -> RobotInput {
    let names = ["A1", "A2"];
    input = announcing(input, "b1");
    input.handover.report.boot_id = Some("b1".into());
    input.handover.report.handover_boot_id = Some("b1".into());
    let announce = input.handover.announce.as_mut().expect("announced");
    announce.software_features = vec![PAYLOAD_SLOTS.to_owned()];
    announce.slots = names.map(str::to_owned).into();
    let read = names.iter().zip(slots);
    input.reported_slot_loads = read.map(|(s, load)| SlotLoad::new(*s, load)).collect();
    input.reported_load = Some(slots.contains(&Some(true)));
    input
}

/// A robot of several slots is asked of the slot the drop is out of: a payload in another says
/// nothing of the one to be put down, whether or not the robot is heard.
#[test]
fn the_slot_of_the_drop_is_asked_and_no_other() {
    for silent in [false, true] {
        for (slots, taken) in [
            ([Some(false), Some(true)], true),
            ([Some(true), Some(false)], false),
            ([None, Some(true)], true),
        ] {
            let mut run = Run::of(core(), &PICK_AND_DROP);
            let slot = |id: &str| DeclaredSlot {
                id: id.to_owned(),
                enabled: true,
                body_offset: None,
                transfer_mrad: Vec::new(),
                accepts: Vec::new(),
            };
            let carrier = Carrier {
                slots: vec![slot("A1"), slot("A2")],
                ..Carrier::default()
            };
            run.core.set_payload_facts(PayloadFacts {
                declared: None,
                carriers: [(run.robot, carrier)].into(),
            });
            run.until("drop", 1);
            let input = by_slot(run.input(), [Some(true), slots[1]]);
            tick(&mut run.core, &[input]);
            let (drop, _) = run.on.take().expect("on it");
            let task = run.core.find_task_mut(drop).expect("the drop");
            task.note_slot(Some("A1".to_owned()));
            let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
            run.fails(drop, HANDSHAKE, Some(report));
            for _ in 0..2 {
                let input = by_slot(run.input(), slots);
                tick(&mut run.core, &[input]);
            }
            let aboard = slots[0] == Some(true);
            let judged = if aboard { "present" } else { "unknown" };
            assert_eq!(row(&run).judgement, judged, "{slots:?}");
            let input = RobotInput {
                available: !silent,
                silent,
                ..by_slot(run.input(), slots)
            };
            tick(&mut run.core, std::slice::from_ref(&input));
            let mission = run.mission();
            let said = run.core.resume_from(mission, Some(AtEquipment), &[input]);
            let expected = if taken {
                Ok(run.robot)
            } else {
                Err(HoldError::PayloadReadAboard)
            };
            assert_eq!(said, expected, "{slots:?}, silent: {silent}");
        }
    }
}

/// A person who settles the order says how it ends, whatever the sensor reads.
#[test]
fn a_payload_read_aboard_is_settled_as_delivered() {
    let mut run = failed_drop(&PICK_AND_DROP);
    reads(&mut run, 2 * STEP_MS, Some(true));
    let mission = run.mission();
    let settled = run.core.settle_held(mission, &Settlement::Delivered);
    settled.expect("settled");
    reads(&mut run, STEP_MS, Some(true));
    assert_eq!(ended_as(&run), Some(HostOrderState::Completed));
}

/// Work put aside after its drop is thought to have put its payload down. Read aboard since, a
/// person is asked where it is, and with nothing said it is put down.
#[test]
fn a_payload_read_aboard_after_a_drop_of_quarantined_work_is_asked_for() {
    for load in [Some(true), Some(false), None] {
        let mut run = Run::of(core(), &AND_AWAY);
        run.until("navigate", 3);
        run.at = OUTSIDE;
        let order = run.core.orders()[0].order().id().as_uuid();
        assert_eq!(run.core.quarantine_order(order).0, 1);
        run.on = None;
        reads(&mut run, 2 * STEP_MS, load);
        if load != Some(true) {
            assert_eq!(row(&run).judgement, "absent");
            assert_eq!(stopped_in(&run), None);
            continue;
        }
        assert_eq!(row(&run).judgement, "present");
        assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
        let mission = run.mission();
        let input = run.input();
        let resumed = run.core.resume_from(mission, None, &[input]);
        assert_eq!(resumed, Ok(run.robot));
        let sent = next(&mut run).spec;
        assert_eq!(sent.target.expect("a place").place(), "B");
        run.until("drop", 1);
        completes(&mut run);
    }
}

/// With its last drop in doubt and its robot not heard, work does not go on for a person who
/// does not say where the payload is: nothing would tell that it is on the robot.
#[test]
fn a_drop_in_doubt_does_not_go_on_unsaid_while_the_robot_is_not_heard() {
    let mut run = drives_off();
    let (drive, _) = run.on.take().expect("on the drive");
    run.at = AT_THE_DROP;
    run.fails(drive, "blocked", None);
    run.tick();
    assert_eq!(row(&run).judgement, "unknown");
    assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
    run.at = OUTSIDE;
    run.tick();
    let mission = run.mission();
    let silent = RobotInput {
        silent: true,
        ..run.input()
    };
    for unheard in [Vec::new(), vec![silent]] {
        let resumed = run.core.resume_from(mission, None, &unheard);
        assert_eq!(resumed, Err(HoldError::NotConfirmedAboard));
        assert!(is_held(&run));
    }
    let input = run.input();
    let resumed = run.core.resume_from(mission, None, &[input]);
    assert_eq!(resumed, Ok(run.robot));
    completes(&mut run);
}
