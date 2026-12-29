//! Work whose robot has, or may have, the payload and keeps refusing it: held, so that a
//! person may settle it or have it go on.

use super::super::destination::tests::{completes_at, key, wider_core};
use super::super::refused_cancels::tests::{ORDER, Run, core_of, floor, port};
use super::super::tests::{
    declare_pallet, handshake_report, order_alarm_on, through_the_ledger, tick,
};
use super::super::{
    Alarm, DISPATCH_REFUSED_CODE, EvidenceGrade, FleetCore, HoldError, HostOrderState, LadenCancel,
    Overrides, REFUSAL_ALARM_AFTER_MS, RobotFaultState, RobotInput, Settlement, SitePolicy, Task,
    TaskState, Uuid, order_alarm,
};
use super::word_tests::{
    AND_AWAY, PICK_AND_DROP, completes, next, row, said_aboard, says, step, stopped_in,
};
use crate::payload_hold::PayloadFound::{AtEquipment, Between, OnRobot};
use crate::payload_hold::{Grounds, PayloadEvidence};
use probe_fleet_interface::equipment::dock_refusal::{
    ALREADY_CARRYING, DEVICE_MOVES, LIFT_BETWEEN, NOTHING_TO_HAND_OVER, PAYLOAD_BETWEEN,
};
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::{
    AlarmGrade, AlarmRecovery, BUSY, HANDSHAKE, LoadAboard, ReportedAlarm,
};
use probe_host_interface::{
    HostCancelRefusalReason, HostEndReason, HostPayloadLocation, HostStepKind,
};

/// What a robot of another make says of a node whose ports nothing tells apart.
const NO_PORT_NAMED: &str = "vda5050: several ports stand at the node, and none is named";
const MINUTE_MS: u64 = 60_000;
/// The clock moves on by a second a step, the tick's own time included.
const STEP_MS: u64 = 1_000;

fn core() -> FleetCore {
    core_of(LadenCancel::RefuseContinue, true)
}

/// The robot has done its pick, and is to drive away from it.
fn picked(steps: &[(HostStepKind, &str)]) -> Run {
    let mut run = Run::of(core(), steps);
    run.until("pick", 1);
    run.does_it();
    run
}

/// The robot stands at the port it is to drop at.
fn at_the_drop() -> Run {
    let mut run = picked(&PICK_AND_DROP);
    run.until("navigate", 1);
    run.does_it();
    run
}

/// An alarm of the robot's that stops it.
fn stops(code: &str) -> ReportedAlarm {
    ReportedAlarm {
        code: code.to_owned(),
        grade: AlarmGrade::Emergency,
        message: String::new(),
        recovery: AlarmRecovery::default(),
        blocks_work: None,
        category: None,
        params: std::collections::BTreeMap::new(),
    }
}

/// How the robot reports itself in a tick.
type As = fn(RobotInput) -> RobotInput;

const WELL: As = |input| input;
const STOPPED: As = |input| RobotInput {
    available: false,
    reported_fault: RobotFaultState::EmergencyStop,
    ..input
};
/// Stopped by the alarm the robot raises as it refuses to come out of a dock.
const HALTED: As = |input| RobotInput {
    reported_alarms: vec![stops("PIO_HALTED_IN_DOCK")],
    ..STOPPED(input)
};
/// Stopped by a person's emergency stop.
const STOPPED_BY_HAND: As = |input| RobotInput {
    reported_alarms: vec![stops("INTERLOCK_ESTOP_INPUT")],
    ..STOPPED(input)
};
/// Both at once.
const HALTED_AND_STOPPED: As = |input| RobotInput {
    reported_alarms: vec![stops("PIO_HALTED_IN_DOCK"), stops("INTERLOCK_ESTOP_INPUT")],
    ..STOPPED(input)
};
const EMPTY: As = |input| RobotInput {
    reported_load: Some(false),
    ..input
};
const LOADED: As = |input| RobotInput {
    reported_load: Some(true),
    ..input
};

/// A tick in which the robot refuses all it is sent for `reason`. Returns how much that was.
fn refuses(run: &mut Run, reason: &str, robot: As) -> usize {
    let input = robot(run.input());
    let sent = tick(&mut run.core, &[input]).dispatches;
    for refused in &sent {
        run.core
            .refuse_dispatch(refused.task_uuid, run.robot, reason);
    }
    sent.len()
}

/// [`refuses`] once for each second of `ms`, and in the tick after, which judges the last.
fn goes_on_refusing(run: &mut Run, ms: u64, reason: &str, robot: As) {
    for _ in 0..ms / STEP_MS {
        let on = STEP_MS - run.core.tick_interval_ms();
        run.core.clock.advance(on).expect("it runs");
        refuses(run, reason, robot);
    }
    refuses(run, reason, robot);
}

fn is_held(run: &Run) -> bool {
    !run.core.held().is_empty()
}

fn refusal_alarm(run: &Run) -> bool {
    let refused = |a: &Alarm| a.code.as_str() == DISPATCH_REFUSED_CODE;
    run.core.active_alarms().any(refused)
}

/// A person takes the payload away and says so: the order ends, and the robot is free.
fn settles(run: &mut Run) {
    let mission = run.mission();
    let place = Settlement::Elsewhere {
        place: "floor".to_owned(),
    };
    run.core.settle_held(mission, &place).expect("settled");
    run.tick();
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::TaskFailed));
    assert!(!is_held(run));
}

/// What another fleet takes back from the ledger of this one.
fn restarted(run: &mut Run) {
    let snapshot = through_the_ledger(&run.core, &[]);
    let mut again = core();
    again.set_host(Box::new(run.host.clone()));
    again.restore(snapshot);
    run.core = again;
}

// ── The robot does not come out of the dock ─────────────────────────────

/// How a pick that stopped is known to have put the payload aboard, with nobody saying so.
#[derive(Debug, Clone, Copy)]
enum Known {
    ByTheEquipment,
    ByTheSensor,
}

/// A pick that stopped, taken for done as a person has the work go on and says nothing of the
/// payload.
fn known_aboard(known: Known) -> Run {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    run.until("pick", 1);
    let (pick, _) = run.on.take().expect("on it");
    let report = match known {
        Known::ByTheEquipment => handshake_report(TransferPhase::After, PayloadHolder::Robot),
        Known::ByTheSensor => handshake_report(TransferPhase::During, PayloadHolder::Unknown),
    };
    run.fails(pick, HANDSHAKE, Some(report));
    run.tick();
    if let Known::ByTheSensor = known {
        refuses(&mut run, BUSY, LOADED);
    }
    assert_eq!(row(&run).judgement, "present");
    let mission = run.mission();
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    assert_eq!(step(&run, "pick").state(), TaskState::Completed);
    run
}

/// Nobody said where the payload was: the fleet took it to be aboard, and the robot, told so,
/// stays in the dock under an alarm. A person says where it is, or settles the order.
#[test]
fn a_pick_the_fleet_took_for_done_may_not_be_after_all() {
    for known in [Known::ByTheEquipment, Known::ByTheSensor] {
        for settled in [false, true] {
            let mut run = known_aboard(known);
            assert_eq!(refuses(&mut run, PAYLOAD_BETWEEN, WELL), 1);
            refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
            assert_eq!(stopped_in(&run).as_deref(), Some("pick"), "{known:?}");
            assert!(row(&run).stopped_step_done);
            if settled {
                settles(&mut run);
                continue;
            }
            assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
            let again = next(&mut run).spec;
            assert_eq!((again.task_type.as_str(), again.attempt), ("pick", 2));
            assert_eq!(again.load, LoadAboard::Empty);
            completes(&mut run);
        }
    }
}

/// The robot said that it finished the pick, and then that its payload or its fork may be
/// between it and the port. That word is in doubt, as a person's is: held at once where it
/// stands under an alarm of its own, and else once it has refused for as long as calls a
/// person.
#[test]
fn a_pick_the_robot_finished_is_in_doubt_once_its_payload_may_hang() {
    for reason in [PAYLOAD_BETWEEN, LIFT_BETWEEN] {
        for alarmed in [true, false] {
            for found in [Some(AtEquipment), Some(OnRobot), None] {
                let mut run = picked(&PICK_AND_DROP);
                assert_eq!(refuses(&mut run, reason, WELL), 1);
                refuses(&mut run, reason, WELL);
                assert!(!is_held(&run), "a moment is no matter for a person");
                if alarmed {
                    refuses(&mut run, reason, STOPPED);
                } else {
                    goes_on_refusing(&mut run, REFUSAL_ALARM_AFTER_MS, reason, WELL);
                }
                assert_eq!(stopped_in(&run).as_deref(), Some("pick"), "{reason}");
                assert!(row(&run).stopped_step_done);
                assert!(!refusal_alarm(&run), "the hold says it");
                let mission = run.mission();
                assert_eq!(run.core.resume_from(mission, found, &[]), Ok(run.robot));
                let sent = next(&mut run).spec;
                if found == Some(AtEquipment) {
                    assert_eq!((sent.task_type.as_str(), sent.attempt), ("pick", 2));
                } else {
                    assert_eq!(sent.task_type, "navigate", "{found:?}");
                }
                completes(&mut run);
            }
        }
    }
}

/// So is a drop with a drive after it: the payload may be aboard still.
#[test]
fn a_drop_the_robot_finished_is_in_doubt_once_its_payload_may_hang() {
    for found in [Some(OnRobot), Some(AtEquipment), None] {
        let mut run = Run::of(core(), &AND_AWAY);
        run.until("drop", 1);
        run.does_it();
        assert_eq!(refuses(&mut run, PAYLOAD_BETWEEN, WELL), 1);
        refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
        assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
        assert_eq!(row(&run).judgement, "unknown");
        let mission = run.mission();
        let input = run.input();
        let resumed = run.core.resume_from(mission, found, &[input]);
        assert_eq!(resumed, Ok(run.robot));
        let sent = next(&mut run).spec;
        if found == Some(OnRobot) {
            assert_eq!((sent.task_type.as_str(), sent.attempt), ("drop", 2));
        } else {
            assert_eq!(sent.task_type, "navigate", "{found:?}");
        }
        completes(&mut run);
    }
}

/// The equipment confirmed that drop, and the robot said since that its payload may hang. Gone on
/// with nobody saying where it is, the robot is not told that it is empty; a person's word that it
/// is at the equipment bears the signals out.
#[test]
fn a_confirmed_drop_in_doubt_does_not_have_the_robot_leave_as_empty_unsaid() {
    for (found, load) in [
        (None, LoadAboard::Unknown),
        (Some(AtEquipment), LoadAboard::Empty),
    ] {
        let mut run = Run::of(core(), &AND_AWAY);
        run.until("drop", 1);
        let (drop, _) = run.on.clone().expect("on it");
        run.does_it();
        assert_eq!(refuses(&mut run, PAYLOAD_BETWEEN, WELL), 1);
        let task = run.core.find_task_mut(drop).expect("the drop");
        task.note_signalled(true);
        refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
        assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
        let mission = run.mission();
        let input = run.input();
        let resumed = run.core.resume_from(mission, found, &[input]);
        assert_eq!(resumed, Ok(run.robot));
        let sent = next(&mut run).spec;
        assert_eq!(sent.task_type, "navigate");
        assert_eq!(sent.load, load, "{found:?}");
        completes(&mut run);
        assert_eq!(run.core.is_known_empty(run.robot), found.is_some());
    }
}

/// Nothing the fleet noted as that drop ended bears it out any more, neither the equipment nor a
/// sensor: the upstream is told no more than that the work ran its course.
#[test]
fn a_drop_in_doubt_gone_on_with_unsaid_rests_on_no_evidence_of_its_own() {
    type Note = fn(&mut Task);
    let cases: [(&str, Note); 3] = [
        ("its signals", |drop| drop.note_signalled(true)),
        ("the port", |drop| drop.note_port_senses(true)),
        ("the robot", |drop| drop.note_load_agreed(true)),
    ];
    for (what, note) in cases {
        for (found, stays) in [(None, false), (Some(AtEquipment), true)] {
            let mut run = Run::of(core(), &AND_AWAY);
            run.until("drop", 1);
            let (drop, _) = run.on.clone().expect("on it");
            run.does_it();
            assert_eq!(refuses(&mut run, PAYLOAD_BETWEEN, WELL), 1);
            note(run.core.find_task_mut(drop).expect("the drop"));
            refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
            let mission = run.mission();
            let input = run.input();
            let resumed = run.core.resume_from(mission, found, &[input]);
            assert_eq!(resumed, Ok(run.robot));
            let drop = run.core.find_task(drop).expect("the drop");
            let grounds = Grounds::of_handover(drop).evidence;
            let own = grounds != PayloadEvidence::Progress;
            assert_eq!(own, stays, "{what} {found:?}: {grounds:?}");
        }
    }
}

/// Once a person has it go on, the robot's word stands again: a stop in the dock after that
/// goes on by itself, as any other does.
#[test]
fn a_doubt_ends_with_the_hold_it_made() {
    let mut run = picked(&PICK_AND_DROP);
    refuses(&mut run, PAYLOAD_BETWEEN, WELL);
    refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
    assert_eq!(says(&mut run, OnRobot), Ok(run.robot));
    run.tick();
    let (drive, _) = run.on.take().expect("the drive");
    run.fails(drive, "blocked", None);
    run.tick();
    assert_eq!(stopped_in(&run), None);
    refuses(&mut run, BUSY, LOADED);
    assert!(!is_held(&run), "it reads its payload aboard");
}

/// A robot that has been busy for a while and then says that its payload may hang has said that
/// for a moment only.
#[test]
fn only_the_time_the_payload_is_said_to_hang_puts_a_finished_pick_in_doubt() {
    let mut run = picked(&PICK_AND_DROP);
    refuses(&mut run, BUSY, WELL);
    goes_on_refusing(&mut run, 14_000, BUSY, WELL);
    goes_on_refusing(&mut run, 2_000, PAYLOAD_BETWEEN, WELL);
    assert!(!is_held(&run));
    goes_on_refusing(&mut run, 40_000, PAYLOAD_BETWEEN, WELL);
    assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
}

/// Whatever else a robot refuses for once it has finished its pick passes by itself: neither a
/// moment of it nor an emergency stop hands the work to a person.
#[test]
fn a_robot_that_finished_its_pick_is_waited_for() {
    for reason in [DEVICE_MOVES, BUSY, "alarm:estop_activated"] {
        let mut run = picked(&PICK_AND_DROP);
        refuses(&mut run, reason, WELL);
        goes_on_refusing(&mut run, 5 * MINUTE_MS, reason, STOPPED);
        assert!(!is_held(&run), "{reason}");
        run.core.clock.advance(MINUTE_MS).expect("it runs");
        assert_eq!(next(&mut run).spec.task_type, "navigate");
        completes(&mut run);
    }
}

/// A robot whose refusal stops it by an alarm of its own is sent nothing until a person resets
/// it. Refusing the same again after that, it is a person's matter: with the count begun anew
/// by each reset nobody would ever be called.
#[test]
fn a_robot_stopped_by_its_own_refusal_is_not_counted_anew() {
    let mut run = picked(&PICK_AND_DROP);
    assert_eq!(refuses(&mut run, DEVICE_MOVES, WELL), 1);
    goes_on_refusing(&mut run, 2 * MINUTE_MS, DEVICE_MOVES, HALTED);
    assert!(!is_held(&run), "it may come out once it is reset");
    assert!(!refusal_alarm(&run), "nothing is offered to it");
    let mut other = picked(&PICK_AND_DROP);
    refuses(&mut other, DEVICE_MOVES, WELL);
    goes_on_refusing(&mut other, 2 * MINUTE_MS, DEVICE_MOVES, HALTED);

    assert_eq!(refuses(&mut run, DEVICE_MOVES, WELL), 1, "offered at once");
    refuses(&mut run, DEVICE_MOVES, HALTED);
    assert!(is_held(&run));
    settles(&mut run);

    assert_eq!(refuses(&mut other, BUSY, WELL), 1);
    refuses(&mut other, BUSY, WELL);
    assert!(!is_held(&other), "another reason is another refusal");
}

/// Time it stands for something else, or is not heard, is none it refuses: back from that it
/// is asked again, and has its minute to come out.
#[test]
fn a_robot_in_a_dock_stopped_by_something_else_is_not_refusing() {
    for away in [SILENT, STOPPED_BY_HAND, HALTED_AND_STOPPED] {
        let mut run = picked(&PICK_AND_DROP);
        refuses(&mut run, DEVICE_MOVES, WELL);
        goes_on_refusing(&mut run, 5 * MINUTE_MS, DEVICE_MOVES, away);
        assert_eq!(refuses(&mut run, DEVICE_MOVES, WELL), 1, "offered at once");
        refuses(&mut run, DEVICE_MOVES, HALTED);
        assert!(!is_held(&run));
        goes_on_refusing(&mut run, 2 * MINUTE_MS, DEVICE_MOVES, HALTED);
        refuses(&mut run, DEVICE_MOVES, WELL);
        refuses(&mut run, DEVICE_MOVES, HALTED);
        assert!(is_held(&run), "it stood by its own refusal since");
    }
}

// ── An empty robot is told to drop ──────────────────────────────────────

/// The work has the payload aboard and the sensor does not: nobody knows where it is, and the
/// upstream may not withdraw the order. A person settles it, puts the payload back and says
/// so, or finds it at the equipment.
#[test]
fn an_empty_robot_that_refuses_to_drop_is_held() {
    for found in [None, Some(OnRobot), Some(AtEquipment)] {
        let mut run = at_the_drop();
        assert_eq!(refuses(&mut run, NOTHING_TO_HAND_OVER, EMPTY), 1);
        goes_on_refusing(&mut run, 9_000, NOTHING_TO_HAND_OVER, EMPTY);
        assert!(!is_held(&run));
        goes_on_refusing(&mut run, 1_000, NOTHING_TO_HAND_OVER, EMPTY);
        assert_eq!(row(&run).judgement, "unknown");
        assert_eq!(row(&run).cause, "task_failed");
        assert_eq!(
            row(&run).refused_reason.as_deref(),
            Some(NOTHING_TO_HAND_OVER),
            "the alarm that said it is gone"
        );
        assert!(row(&run).can_resume);
        assert_eq!(refuses(&mut run, NOTHING_TO_HAND_OVER, EMPTY), 0);
        assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
        let Some(found) = found else {
            settles(&mut run);
            continue;
        };
        assert_eq!(says(&mut run, found), Ok(run.robot));
        if found == OnRobot {
            let sent = next(&mut run).spec;
            assert_eq!(sent.task_type, "drop");
            assert!(matches!(sent.load, LoadAboard::Laden(_)));
        }
        completes(&mut run);
    }
}

/// A sensor that read empty for a moment holds nothing: not once, not at the end of a long
/// refusal for something else, and not where it reads the payload again by the time a person
/// would be called.
#[test]
fn a_sensor_that_blinked_holds_nothing() {
    let mut run = at_the_drop();
    refuses(&mut run, NOTHING_TO_HAND_OVER, EMPTY);
    run.core.clock.advance(STEP_MS).expect("it runs");
    assert_eq!(next(&mut run).spec.task_type, "drop");
    completes(&mut run);

    let mut run = at_the_drop();
    refuses(&mut run, BUSY, LOADED);
    goes_on_refusing(&mut run, 14_000, BUSY, LOADED);
    goes_on_refusing(&mut run, 2_000, NOTHING_TO_HAND_OVER, EMPTY);
    assert!(!is_held(&run), "empty for two seconds of sixteen");

    let mut run = at_the_drop();
    refuses(&mut run, NOTHING_TO_HAND_OVER, EMPTY);
    goes_on_refusing(&mut run, 9_000, NOTHING_TO_HAND_OVER, EMPTY);
    goes_on_refusing(&mut run, 2_000, NOTHING_TO_HAND_OVER, LOADED);
    assert!(!is_held(&run), "it reads its payload again");
}

// ── A loaded robot is told to pick ──────────────────────────────────────

/// The robot stands at the port it is to pick at, for the first time.
fn at_the_pick() -> Run {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    run.until("navigate", 1);
    run.does_it();
    run
}

/// The robot is to pick again: said to be aboard, the payload kept it in the dock, and was
/// then said to be at the equipment.
fn picking_again() -> Run {
    let mut run = said_aboard();
    refuses(&mut run, PAYLOAD_BETWEEN, WELL);
    refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
    assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
    run
}

/// A pick is not done, and its payload may be aboard all the same: the upstream may not
/// withdraw the order. A person settles it, has the pick be done with the payload aboard, or
/// takes that off and has it picked.
#[test]
fn a_loaded_robot_that_refuses_to_pick_is_held() {
    for again in [true, false] {
        for found in [None, Some(OnRobot), Some(AtEquipment)] {
            let mut run = if again {
                picking_again()
            } else {
                at_the_pick()
            };
            assert_eq!(refuses(&mut run, ALREADY_CARRYING, LOADED), 1);
            run.host.cancel_request(ORDER, "m-1");
            goes_on_refusing(&mut run, 9_000, ALREADY_CARRYING, LOADED);
            let told = run.host.status_of(ORDER).expect("told");
            let refusal = told.cancel_refusal.expect("refused").reason;
            assert_eq!(refusal, HostCancelRefusalReason::PayloadMayBeAboard);
            assert!(!is_held(&run));
            goes_on_refusing(&mut run, 1_000, ALREADY_CARRYING, LOADED);
            for _ in 0..3 {
                assert_eq!(refuses(&mut run, ALREADY_CARRYING, LOADED), 0);
                assert_eq!(row(&run).judgement, "unknown", "which one is it?");
            }
            assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
            assert!(!row(&run).stopped_step_done);
            let Some(found) = found else {
                settles(&mut run);
                continue;
            };
            assert_eq!(says(&mut run, found), Ok(run.robot));
            let sent = next(&mut run).spec;
            if found == OnRobot {
                assert_eq!(sent.task_type, "navigate", "the pick is done");
                assert!(matches!(sent.load, LoadAboard::Laden(_)));
            } else {
                assert_eq!(sent.task_type, "pick");
            }
            completes(&mut run);
        }
    }
}

/// A sensor that reads none any more holds nothing: the pick goes out again.
#[test]
fn a_loaded_reading_that_passes_holds_nothing() {
    let mut run = picking_again();
    refuses(&mut run, ALREADY_CARRYING, LOADED);
    goes_on_refusing(&mut run, 9_000, ALREADY_CARRYING, LOADED);
    goes_on_refusing(&mut run, 4_000, ALREADY_CARRYING, EMPTY);
    assert!(!is_held(&run));
    run.core.clock.advance(5_000).expect("it runs");
    assert_eq!(refuses(&mut run, ALREADY_CARRYING, EMPTY), 1, "offered");
    assert!(!is_held(&run));
}

// ── Any other reason ────────────────────────────────────────────────────

/// Refused for a minute the work is held, whatever the reason and wherever it has got to, and
/// not a second before.
#[test]
fn work_refused_for_a_minute_is_held_whatever_the_reason() {
    let after_the_pick = || picked(&PICK_AND_DROP);
    let steps: [(&str, &dyn Fn() -> Run); 3] = [
        ("pick", &at_the_pick),
        ("navigate", &after_the_pick),
        ("drop", &at_the_drop),
    ];
    for (name, run) in steps {
        for settled in [true, false] {
            let mut run = run();
            assert_eq!(refuses(&mut run, NO_PORT_NAMED, WELL), 1);
            goes_on_refusing(&mut run, MINUTE_MS - STEP_MS, NO_PORT_NAMED, WELL);
            assert!(!is_held(&run), "{name}: 59 s");
            assert!(refusal_alarm(&run), "{name}: a person is told before");
            goes_on_refusing(&mut run, STEP_MS, NO_PORT_NAMED, WELL);
            assert!(is_held(&run), "{name}: 60 s");
            assert!(!refusal_alarm(&run));
            let mission = run.mission();
            assert!(order_alarm_on(&run.core, order_alarm::HELD_CODE, mission).is_some());
            if settled {
                settles(&mut run);
                continue;
            }
            let mission = run.mission();
            assert_eq!(run.core.resume_held(mission), Ok(run.robot));
            assert_eq!(next(&mut run).spec.task_type, name);
            completes(&mut run);
        }
    }
}

/// The fleet does not know what would have the robot take the work, so a payload known to be
/// aboard does not have it go on by itself: held, sent and held again, nobody could act on it.
#[test]
fn work_held_for_a_refusal_waits_for_a_person_at_every_site() {
    for min_grade in [EvidenceGrade::L1, EvidenceGrade::L2, EvidenceGrade::L3] {
        for robot in [WELL, LOADED] {
            let mut run = picked(&PICK_AND_DROP);
            run.core.set_site_policy(SitePolicy {
                min_grade,
                ..SitePolicy::default()
            });
            refuses(&mut run, NO_PORT_NAMED, robot);
            goes_on_refusing(&mut run, MINUTE_MS, NO_PORT_NAMED, robot);
            for _ in 0..5 {
                assert_eq!(refuses(&mut run, NO_PORT_NAMED, robot), 0);
            }
            assert!(is_held(&run), "{min_grade:?}");
        }
    }
}

/// With nothing aboard the work is not held however long it is refused: the upstream may
/// withdraw it.
#[test]
fn refused_work_with_nothing_aboard_is_not_held() {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    assert_eq!(refuses(&mut run, NO_PORT_NAMED, WELL), 1);
    goes_on_refusing(&mut run, 5 * MINUTE_MS, NO_PORT_NAMED, WELL);
    assert!(!is_held(&run));
    assert!(refusal_alarm(&run));
    run.withdraw("m-1");
    run.tick();
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Cancelled);

    let mut run = Run::of(core(), &AND_AWAY);
    run.until("drop", 1);
    run.does_it();
    assert_eq!(refuses(&mut run, NO_PORT_NAMED, WELL), 1);
    goes_on_refusing(&mut run, 5 * MINUTE_MS, NO_PORT_NAMED, WELL);
    assert!(!is_held(&run), "its payload is put down");
}

/// Before the hold the upstream is refused, and with the hold a person ends the order.
#[test]
fn an_order_the_upstream_may_not_withdraw_ends_by_a_person() {
    let mut run = at_the_drop();
    refuses(&mut run, NOTHING_TO_HAND_OVER, EMPTY);
    run.host.cancel_request(ORDER, "m-1");
    goes_on_refusing(
        &mut run,
        REFUSAL_ALARM_AFTER_MS,
        NOTHING_TO_HAND_OVER,
        EMPTY,
    );
    let told = run.host.status_of(ORDER).expect("told");
    let refusal = told.cancel_refusal.expect("refused").reason;
    assert_eq!(refusal, HostCancelRefusalReason::PayloadMayBeAboard);
    settles(&mut run);
}

/// Refusals an emergency stop comes between are not one long refusal.
#[test]
fn an_emergency_stop_does_not_count_as_refusing() {
    let mut run = at_the_drop();
    refuses(&mut run, BUSY, WELL);
    goes_on_refusing(&mut run, 5 * MINUTE_MS, BUSY, STOPPED);
    refuses(&mut run, BUSY, WELL);
    refuses(&mut run, BUSY, WELL);
    assert!(!is_held(&run));
    goes_on_refusing(&mut run, MINUTE_MS, BUSY, WELL);
    assert!(is_held(&run));
}

/// Work the fleet itself does not offer for a while, as while the way is not free, is not
/// refused then; nor is the refusal before forgotten.
#[test]
fn time_the_work_is_not_offered_neither_counts_nor_ends_the_count() {
    let mut run = at_the_drop();
    refuses(&mut run, BUSY, WELL);
    goes_on_refusing(&mut run, 40_000, BUSY, WELL);
    run.core.awaiting_handover = true;
    let ticks = 2 * MINUTE_MS / run.core.tick_interval_ms();
    for _ in 0..ticks {
        assert_eq!(refuses(&mut run, BUSY, WELL), 0);
    }
    run.core.awaiting_handover = false;
    goes_on_refusing(&mut run, 18_000, BUSY, WELL);
    assert!(!is_held(&run), "58 s of refusing");
    goes_on_refusing(&mut run, 4_000, BUSY, WELL);
    assert!(is_held(&run));
}

/// A robot whose answers come ticks later refuses as long as one that answers at once, and
/// nothing is held while an answer is out: it may be that it took the work.
#[test]
fn a_refusal_that_comes_late_counts_as_one_at_once() {
    let mut run = at_the_drop();
    for _ in 0..90 {
        run.core.clock.advance(400).expect("it runs");
        let input = run.input();
        let sent = tick(&mut run.core, &[input]).dispatches;
        let Some(sent) = sent.first().map(|d| d.task_uuid) else {
            continue;
        };
        run.core.set_awaited_answers([(sent, run.robot)].into());
        for _ in 0..3 {
            let input = run.input();
            tick(&mut run.core, &[input]);
            assert!(!is_held(&run), "its answer is awaited");
        }
        run.core.set_awaited_answers([].into());
        run.core.refuse_dispatch(sent, run.robot, BUSY);
    }
    goes_on_refusing(&mut run, 40_000, BUSY, WELL);
    assert!(is_held(&run));
}

// ── Restarts ────────────────────────────────────────────────────────────

/// How long a robot has refused is not kept over a restart: it is counted from the first
/// refusal the new run hears.
#[test]
fn a_restart_counts_a_refusal_anew() {
    let mut run = at_the_drop();
    refuses(&mut run, NO_PORT_NAMED, WELL);
    goes_on_refusing(&mut run, 50_000, NO_PORT_NAMED, WELL);
    restarted(&mut run);
    while refuses(&mut run, NO_PORT_NAMED, WELL) == 0 {}
    goes_on_refusing(&mut run, MINUTE_MS - STEP_MS, NO_PORT_NAMED, WELL);
    assert!(!is_held(&run));
    goes_on_refusing(&mut run, STEP_MS, NO_PORT_NAMED, WELL);
    settles(&mut run);
}

/// What the hold is for is kept over a restart: the step in doubt takes a person's word, and
/// the work waits for them.
#[test]
fn a_restart_keeps_what_the_work_is_held_for() {
    for reason in [PAYLOAD_BETWEEN, NO_PORT_NAMED] {
        let mut run = picked(&PICK_AND_DROP);
        run.core.set_site_policy(SitePolicy {
            min_grade: EvidenceGrade::L3,
            ..SitePolicy::default()
        });
        refuses(&mut run, reason, WELL);
        goes_on_refusing(&mut run, MINUTE_MS, reason, WELL);
        assert!(is_held(&run), "{reason}");
        restarted(&mut run);
        for _ in 0..5 {
            assert_eq!(refuses(&mut run, reason, LOADED), 0);
        }
        assert!(is_held(&run), "{reason}");
        let found = says(&mut run, AtEquipment);
        if reason == NO_PORT_NAMED {
            assert_eq!(found, Err(HoldError::PayloadNotAboard));
            settles(&mut run);
            continue;
        }
        assert_eq!(found, Ok(run.robot));
        assert_eq!(next(&mut run).spec.task_type, "pick");
        completes(&mut run);
    }
}

/// A person's word on a step is in doubt whatever the robot refuses for, as before.
#[test]
fn a_persons_word_is_in_doubt_whatever_the_reason() {
    let mut run = said_aboard();
    refuses(&mut run, BUSY, WELL);
    goes_on_refusing(&mut run, REFUSAL_ALARM_AFTER_MS, BUSY, WELL);
    assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
    let robot: Uuid = run.robot;
    assert_eq!(says(&mut run, AtEquipment), Ok(robot));
}

// ── The limit is reached by a refusal, not by the clock ─────────────────

/// A robot that would take the work by the time the limit is reached is asked once more then,
/// however long the wait it had come to, and takes it: nobody is called.
#[test]
fn a_robot_is_asked_once_more_before_a_person_is_called() {
    // The step before is in doubt after ten seconds, and anything else after a minute.
    type Case = (&'static str, fn() -> Run, u64, u64);
    let cases: [Case; 2] = [
        ("after ten seconds", said_aboard, 8_000, 10_000),
        ("after a minute", at_the_drop, 32_000, MINUTE_MS),
    ];
    for (name, run, refused_ms, limit_ms) in cases {
        let mut run = run();
        refuses(&mut run, BUSY, WELL);
        goes_on_refusing(&mut run, refused_ms, BUSY, WELL);
        let mut waited_ms = refused_ms;
        while run.on.is_none() {
            assert!(waited_ms < limit_ms, "{name}: not asked by {waited_ms} ms");
            let on = STEP_MS - run.core.tick_interval_ms();
            run.core.clock.advance(on).expect("it runs");
            run.tick();
            waited_ms += STEP_MS;
        }
        assert!(!is_held(&run), "{name}");
        completes(&mut run);
    }
}

/// Asked at a limit out of its turn, the robot is asked again at the pace it had come to.
/// With nothing aboard the work is never held, and there is no limit to ask at.
#[test]
fn the_question_at_the_limit_does_not_change_the_pace() {
    let with_nothing_aboard = || Run::of(core(), &PICK_AND_DROP);
    let cases: [(&dyn Fn() -> Run, &[u64]); 2] = [
        (&at_the_drop, &[0, 1, 3, 7, 10, 15, 31, 60]),
        (&with_nothing_aboard, &[0, 1, 3, 7, 15, 31, 61, 91]),
    ];
    for (run, asked) in cases {
        let mut run = run();
        let mut sent = Vec::new();
        for second in 0..=95 {
            if refuses(&mut run, NO_PORT_NAMED, WELL) > 0 {
                sent.push(second);
            }
            let on = STEP_MS - run.core.tick_interval_ms();
            run.core.clock.advance(on).expect("it runs");
        }
        assert_eq!(sent, asked);
    }
}

/// Work decided and not sent, as while the ledger does not take what it is to hold first, is
/// not refused meanwhile: neither that time nor one more refusal after it calls a person.
#[test]
fn time_the_work_is_decided_and_does_not_go_out_does_not_count() {
    let cases: [(fn() -> Run, u64); 2] = [(said_aboard, 10_000), (at_the_drop, MINUTE_MS)];
    for (run, hold_ms) in cases {
        let mut run = run();
        refuses(&mut run, BUSY, WELL);
        let mut decided = 0;
        for _ in 0..2 * MINUTE_MS / run.core.tick_interval_ms() {
            let input = run.input();
            for sent in tick(&mut run.core, &[input]).dispatches {
                run.core.hold_for_ledger(sent.task_uuid, run.robot);
                decided += 1;
            }
            assert!(!is_held(&run), "refused once");
        }
        assert!(decided > 0);
        refuses(&mut run, BUSY, WELL);
        refuses(&mut run, BUSY, WELL);
        assert!(!is_held(&run), "refused twice in {hold_ms} ms");
        goes_on_refusing(&mut run, hold_ms, BUSY, WELL);
        assert!(is_held(&run));
    }
}

// ── A robot that is not there for a moment ──────────────────────────────

const SILENT: As = |input| RobotInput {
    available: false,
    silent: true,
    ..input
};

/// A robot that takes no work for a moment now and then, whatever the reason, is counted on
/// where it was as it refuses the same again. The upstream may not withdraw the order, so with
/// the count begun anew each time nobody could ever end it.
#[test]
fn a_robot_out_of_reach_for_a_moment_is_counted_on() {
    for away in [SILENT, STOPPED] {
        let mut run = at_the_drop();
        refuses(&mut run, NO_PORT_NAMED, WELL);
        let mut refused_ms = 0;
        while !is_held(&run) {
            assert!(refused_ms <= 80_000, "{refused_ms} ms of refusing");
            goes_on_refusing(&mut run, 20_000, NO_PORT_NAMED, WELL);
            refused_ms += 20_000;
            goes_on_refusing(&mut run, 3_000, NO_PORT_NAMED, away);
        }
        assert!(refused_ms >= 60_000, "{refused_ms} ms of refusing");
        settles(&mut run);
    }
}

/// Refusing something else once it is back, it is counted anew. While it could take work all
/// along, a change of the reason counts on.
#[test]
fn another_reason_after_a_pause_is_another_refusal() {
    for pauses in [true, false] {
        let mut run = at_the_drop();
        refuses(&mut run, BUSY, WELL);
        goes_on_refusing(&mut run, 40_000, BUSY, WELL);
        if pauses {
            goes_on_refusing(&mut run, 2_000, BUSY, SILENT);
        }
        goes_on_refusing(&mut run, 40_000, NO_PORT_NAMED, WELL);
        assert_eq!(is_held(&run), !pauses);
    }
}

// ── A drop in doubt whose robot left the dock ───────────────────────────

/// Off the node it worked at.
const OUTSIDE: (f64, f64) = (15.0, 0.0);

/// How the drop came to be taken for done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DoneBy {
    ThePerson,
    TheRobot,
}

/// The payload is said to be put down, and the robot refused to drive on from there. People
/// have moved it out of the dock since.
fn left_the_drop(done_by: DoneBy, load: As) -> Run {
    let mut run = Run::of(core(), &AND_AWAY);
    run.until("drop", 1);
    match done_by {
        DoneBy::TheRobot => run.does_it(),
        DoneBy::ThePerson => {
            let (drop, _) = run.on.take().expect("on it");
            let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
            run.fails(drop, HANDSHAKE, Some(report));
            run.tick();
            assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
        }
    }
    refuses(&mut run, PAYLOAD_BETWEEN, WELL);
    refuses(&mut run, PAYLOAD_BETWEEN, STOPPED);
    assert_eq!(stopped_in(&run).as_deref(), Some("drop"));
    run.at = OUTSIDE;
    refuses(&mut run, PAYLOAD_BETWEEN, load);
    run
}

/// Its payload read aboard, or found there by a person, was not put down: the order does not
/// go on by itself to its end with the payload on the robot. The robot takes it back to the
/// port and puts it down.
#[test]
fn a_payload_aboard_after_its_drop_is_put_down_before_the_work_goes_on() {
    for done_by in [DoneBy::ThePerson, DoneBy::TheRobot] {
        for (load, found) in [
            (LOADED, None),
            (LOADED, Some(OnRobot)),
            (WELL, Some(OnRobot)),
        ] {
            let mut run = left_the_drop(done_by, load);
            run.core.set_site_policy(SitePolicy {
                min_grade: EvidenceGrade::L3,
                ..SitePolicy::default()
            });
            for _ in 0..5 {
                assert_eq!(refuses(&mut run, PAYLOAD_BETWEEN, load), 0, "{done_by:?}");
            }
            assert_eq!(stopped_in(&run).as_deref(), Some("drop"), "{done_by:?}");
            assert!(row(&run).stopped_step_done);
            assert!(!row(&run).can_finish_midway);
            assert_eq!(says(&mut run, Between), Err(HoldError::NotMidway));

            let mission = run.mission();
            let input = run.input();
            let resumed = run.core.resume_from(mission, found, &[input]);
            assert_eq!(resumed, Ok(run.robot), "{done_by:?}, {found:?}");
            let sent = next(&mut run).spec;
            assert_eq!(sent.task_type, "navigate");
            assert_eq!(sent.target.expect("a place").place(), "B", "back to it");
            assert!(matches!(sent.load, LoadAboard::Laden(_)));
            run.tick();
            run.does_it();
            let sent = next(&mut run).spec;
            assert_eq!((sent.task_type.as_str(), sent.attempt), ("drop", 2));
            completes(&mut run);
        }
    }
}

/// Found at the equipment, the payload is where the work left it, and that goes on. Not where
/// the robot, away from the port, reads it aboard: the order would end with it there.
#[test]
fn a_payload_at_the_equipment_after_its_drop_has_the_work_go_on() {
    for done_by in [DoneBy::ThePerson, DoneBy::TheRobot] {
        for load in [WELL, EMPTY] {
            let mut run = left_the_drop(done_by, load);
            assert_eq!(says(&mut run, AtEquipment), Ok(run.robot), "{done_by:?}");
            let sent = next(&mut run).spec;
            assert_eq!(sent.task_type, "navigate");
            assert_eq!(sent.target.expect("a place").place(), "A");
            completes(&mut run);
        }
        let mut run = left_the_drop(done_by, LOADED);
        let refused = says(&mut run, AtEquipment);
        assert_eq!(refused, Err(HoldError::PayloadReadAboard));
        assert!(is_held(&run));
        settles(&mut run);
    }
}

/// With no way back to the port, or a robot nobody hears, the person hears that the payload
/// cannot be put down there. Nothing is changed.
#[test]
fn a_drop_that_cannot_be_done_again_is_refused() {
    type Case = (&'static str, fn(&mut Run) -> Vec<RobotInput>);
    let no_way = |run: &mut Run| {
        let shut = [("link", "MB", false), ("link", "AB", false)];
        run.core.set_overrides(Overrides::from_wire(shut));
        vec![run.input()]
    };
    let no_place = |run: &mut Run| {
        let ports = [port("P-SRC", "M")];
        run.core
            .set_world_with_ports(floor(true), Vec::new(), &ports);
        vec![run.input()]
    };
    let unheard = |_: &mut Run| Vec::new();
    let cases: [Case; 3] = [
        ("no way", no_way),
        ("no place", no_place),
        ("not heard", unheard),
    ];
    for (name, breaks) in cases {
        let mut run = left_the_drop(DoneBy::TheRobot, WELL);
        run.at = (10.0, 0.0);
        let inputs = breaks(&mut run);
        let before = step(&run, "drop").clone();
        let mission = run.mission();
        let refused = run.core.resume_from(mission, Some(OnRobot), &inputs);
        assert_eq!(refused, Err(HoldError::CannotPutDownThere), "{name}");
        assert_eq!(step(&run, "drop"), &before, "{name}");
        settles(&mut run);
    }
}

/// A payload never put down is not sent on by the drive that was to come after its drop:
/// coming there would end the order as one that delivered it.
#[test]
fn a_payload_never_put_down_is_not_sent_on_by_the_drive_after() {
    let mut run = left_the_drop(DoneBy::TheRobot, LOADED);
    assert!(!row(&run).can_redirect);
    let mission = run.mission();
    let input = run.input();
    let sent = run.core.redirect_held(mission, "A", Some("kim"), &[input]);
    assert_eq!(sent, Err(HoldError::NotRedirectable));
    settles(&mut run);
}

/// So it is with work put aside for something else after its drop: found on the robot, the
/// payload is put down before anything goes on.
#[test]
fn a_payload_found_aboard_after_a_drop_of_quarantined_work_is_put_down() {
    let mut run = Run::of(core(), &AND_AWAY);
    run.until("navigate", 3);
    run.at = OUTSIDE;
    let order = run.core.orders()[0].order().id().as_uuid();
    assert_eq!(run.core.quarantine_order(order).0, 1);
    run.on = None;
    refuses(&mut run, BUSY, WELL);
    assert_eq!(row(&run).judgement, "absent");
    assert_eq!(stopped_in(&run), None);
    assert_eq!(says(&mut run, OnRobot), Ok(run.robot));
    let sent = next(&mut run).spec;
    assert_eq!(sent.target.expect("a place").place(), "B");
    run.until("drop", 1);
    completes(&mut run);
}

// ── A pick that never went out ──────────────────────────────────────────

/// What the sensor reads of a robot that has yet to start its pick is not known to be the
/// payload of its order, whatever the robot refused the pick for: only a person says so.
#[test]
fn a_pick_that_never_went_out_is_not_done_by_a_reading() {
    for found in [None, Some(OnRobot)] {
        let mut run = at_the_pick();
        refuses(&mut run, NO_PORT_NAMED, WELL);
        goes_on_refusing(&mut run, MINUTE_MS, NO_PORT_NAMED, WELL);
        for _ in 0..3 {
            refuses(&mut run, NO_PORT_NAMED, LOADED);
        }
        assert_eq!(row(&run).judgement, "unknown");
        let mission = run.mission();
        assert_eq!(run.core.resume_from(mission, found, &[]), Ok(run.robot));
        let kind = if found.is_some() { "navigate" } else { "pick" };
        assert_eq!(next(&mut run).spec.task_type, kind);
        completes(&mut run);
    }
}

// ── What else becomes of work held for a refusal ────────────────────────

/// The robot has refused its drive to the destination for a minute.
fn held_on_its_way(core: FleetCore, steps: &[(HostStepKind, &str)]) -> Run {
    let mut run = Run::of(core, steps);
    run.until("pick", 1);
    run.does_it();
    refuses(&mut run, NO_PORT_NAMED, WELL);
    goes_on_refusing(&mut run, MINUTE_MS, NO_PORT_NAMED, WELL);
    assert!(is_held(&run));
    run
}

/// A person sends the payload elsewhere. Refused there as well, the work is held again.
#[test]
fn work_held_for_a_refusal_is_sent_elsewhere_by_a_person() {
    for refused_again in [false, true] {
        let people_take_it_off = [PICK_AND_DROP[0], (HostStepKind::Move, "B")];
        let mut run = held_on_its_way(core(), &people_take_it_off);
        let mission = run.mission();
        let input = run.input();
        let sent = run.core.redirect_held(mission, "W", Some("kim"), &[input]);
        assert_eq!(sent, Ok(run.robot));
        if refused_again {
            while refuses(&mut run, BUSY, WELL) == 0 {}
            goes_on_refusing(&mut run, MINUTE_MS, BUSY, WELL);
            assert_eq!(row(&run).refused_reason.as_deref(), Some(BUSY));
            settles(&mut run);
            continue;
        }
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Failed);
        let place = "W".to_owned();
        assert_eq!(
            end.payload_location,
            Some(HostPayloadLocation::Named { place })
        );
    }
}

/// The upstream gives the payload another destination: the work stands until a person has it
/// go on, and goes there then.
#[test]
fn work_held_for_a_refusal_takes_a_new_destination_and_stands() {
    let mut run = held_on_its_way(wider_core(LadenCancel::RefuseContinue), &PICK_AND_DROP);
    let input = run.input();
    let change = run
        .core
        .change_destination(&key(), "P-ALT", Some("r-1"), &[input]);
    assert_eq!(change.expect("taken").went_on, None);
    for _ in 0..3 {
        assert_eq!(refuses(&mut run, BUSY, WELL), 0);
    }
    let mission = run.mission();
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    completes_at(&mut run, "P-ALT");
}

/// The payload outstays its limit while the work is held: gone on with, the order ends overdue.
/// Settled, it ends for what held it.
#[test]
fn work_held_for_a_refusal_ends_overdue_once_its_limit_passes() {
    for settled in [false, true] {
        let mut core = core();
        declare_pallet(&mut core, Some(3_600));
        let mut run = held_on_its_way(core, &PICK_AND_DROP);
        run.core.clock.advance(3_600_000).expect("the limit passes");
        assert_eq!(refuses(&mut run, BUSY, WELL), 0);
        if settled {
            settles(&mut run);
            continue;
        }
        let mission = run.mission();
        assert_eq!(run.core.resume_held(mission), Ok(run.robot));
        let end = run.runs_to_its_end();
        assert_eq!(end.end_reason, Some(HostEndReason::DeadlineExceeded));
    }
}
