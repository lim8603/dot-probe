//! A person's word that a stopped pick or drop is done, taken back: the robot does not come
//! out of the dock, as the payload is not where they said.

use super::super::refused_cancels::tests::{ORDER, Run, core_of, floor, port};
use super::super::tests::{
    declare_pallet, equipment_port, handshake_report, pinned, sensing, through_the_ledger, tick,
};
use super::super::{
    Alarm, DISPATCH_REFUSED_CODE, DispatchIntent, EndReason, EvidenceGrade, FleetCore, HoldError,
    HostOrderState, LadenCancel, ProbeEvent, ProtocolExecutor, REFUSAL_ALARM_AFTER_MS,
    RobotFaultState, RobotInput, RobotTaskEvent, SitePolicy, TaskState, Uuid, WorldContext,
};
use crate::payload_hold::PayloadFound::{self, AtEquipment, Between, OnRobot};
use crate::task::Task;
use crate::wire::HeldMission;
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::{HANDSHAKE, LoadAboard};
use probe_host_interface::HostStepKind::{self, Drop, Move, Pick};
use probe_host_interface::{HostEndReason, HostPayloadLocation};

pub(super) const PICK_AND_DROP: [(HostStepKind, &str); 2] = [(Pick, "P-SRC"), (Drop, "P-DST")];
pub(super) const AND_AWAY: [(HostStepKind, &str); 3] =
    [(Pick, "P-SRC"), (Drop, "P-DST"), (Move, "A")];

/// How the robot does not come out of the dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stays {
    /// It refuses the drive, and an alarm of its own stops it.
    Refusing,
    /// It fails the drive before it says that it started it.
    Unstarted,
    /// It says it started the drive, and fails it where it stands.
    Started,
}

const STAYS: [Stays; 3] = [Stays::Refusing, Stays::Unstarted, Stays::Started];

fn core() -> FleetCore {
    core_of(LadenCancel::RefuseContinue, true)
}

/// The first `kind` the robot comes to fails with its payload anywhere, and the work is held.
fn stops_in(run: &mut Run, kind: &str) {
    run.until(kind, 1);
    let (step, _) = run.on.take().expect("on it");
    let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    run.fails(step, HANDSHAKE, Some(report));
    run.tick();
    assert_eq!(run.core.held().len(), 1);
}

/// A pick that stopped, done by the word of a person who finds the payload aboard.
pub(super) fn said_aboard() -> Run {
    said_aboard_in(core())
}

fn said_aboard_in(core: FleetCore) -> Run {
    let mut run = Run::of(core, &PICK_AND_DROP);
    stops_in(&mut run, "pick");
    assert_eq!(says(&mut run, OnRobot), Ok(run.robot));
    run
}

/// A drop that stopped, done by the word of a person who finds the payload at the equipment,
/// with a drive left after it.
fn said_put_down() -> Run {
    let mut run = Run::of(core(), &AND_AWAY);
    stops_in(&mut run, "drop");
    assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
    run
}

/// A tick in which the robot refuses all it is sent, for no reason that tells of its payload.
/// Returns that.
fn refuses(run: &mut Run) -> Vec<DispatchIntent> {
    let input = run.input();
    let sent = tick(&mut run.core, &[input]).dispatches;
    for refused in &sent {
        let reason = probe_fleet_interface::dock_refusal::DEVICE_MOVES;
        run.core
            .refuse_dispatch(refused.task_uuid, run.robot, reason);
    }
    sent
}

/// The drive after the step said to be done does not take the robot out of the dock.
fn stays(run: &mut Run, how: Stays) {
    if how == Stays::Refusing {
        assert_eq!(refuses(run).len(), 1);
        let alarmed = RobotInput {
            available: false,
            reported_fault: RobotFaultState::EmergencyStop,
            ..run.input()
        };
        tick(&mut run.core, &[alarmed]);
        return;
    }
    run.tick();
    let (drive, kind) = run.on.take().expect("the drive");
    assert_eq!(kind, "navigate");
    if how == Stays::Unstarted {
        run.says.clear();
    }
    run.fails(drive, "blocked", None);
    run.tick();
}

pub(super) fn row(run: &Run) -> HeldMission {
    let mut rows = run.core.held_missions();
    assert_eq!(rows.len(), 1, "one is held");
    rows.remove(0)
}

pub(super) fn stopped_in(run: &Run) -> Option<String> {
    row(run).stopped_in
}

pub(super) fn says(run: &mut Run, found: PayloadFound) -> Result<Uuid, HoldError> {
    let mission = run.mission();
    let says = run.says.clone();
    let input = run.input();
    run.says = says;
    run.core.resume_from(mission, Some(found), &[input])
}

pub(super) fn step<'a>(run: &'a Run, kind: &str) -> &'a Task {
    let mut tasks = run.core.missions()[0].dag().tasks().iter();
    tasks.find(|t| t.task_type() == kind).expect("the step")
}

/// What the robot is sent next.
pub(super) fn next(run: &mut Run) -> DispatchIntent {
    for _ in 0..4 {
        if let Some(sent) = run.tick().dispatches.into_iter().next() {
            return sent;
        }
    }
    panic!("nothing is sent: {:?}", run.core.held());
}

pub(super) fn completes(run: &mut Run) {
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

/// Whatever keeps the robot in the dock, the pick is the step the work stopped in. Found at
/// the equipment, the payload is picked up by a new try that goes out as empty.
#[test]
fn a_payload_said_to_be_aboard_may_be_found_at_the_equipment_after_all() {
    for how in STAYS {
        let mut run = said_aboard();
        let first = step(&run, "pick").clone();
        assert!(first.is_said_done());
        stays(&mut run, how);
        assert_eq!(stopped_in(&run).as_deref(), Some("pick"), "{how:?}");
        assert!(row(&run).stopped_step_done, "{how:?}: done by their word");
        assert!(row(&run).can_resume);

        assert_eq!(says(&mut run, AtEquipment), Ok(run.robot), "{how:?}");
        let again = next(&mut run);
        assert_eq!(again.spec.task_type, "pick", "{how:?}");
        assert_eq!(again.spec.attempt, first.attempt() + 1);
        assert_ne!(again.task_uuid, first.id().as_uuid());
        assert_eq!(again.spec.load, LoadAboard::Empty);
        completes(&mut run);
    }
}

/// Aboard as they said, or with nothing said, the drive goes out again and the pick does not.
#[test]
fn the_same_word_again_or_none_sends_the_drive_again() {
    for how in STAYS {
        for found in [Some(OnRobot), None] {
            let mut run = said_aboard();
            stays(&mut run, how);
            run.core.take_events();
            let mission = run.mission();
            assert_eq!(run.core.resume_from(mission, found, &[]), Ok(run.robot));
            let events = run.core.take_events();
            let done = |e: &ProbeEvent| e.type_name() == "TaskCompleted";
            assert!(!events.iter().any(done), "the pick was done once");
            let again = next(&mut run);
            assert_eq!(again.spec.task_type, "navigate", "{how:?}, {found:?}");
            assert!(matches!(again.spec.load, LoadAboard::Laden(_)));
            completes(&mut run);
        }
    }
}

/// Stuck between the two, the transfer is finished from there where both sides can.
#[test]
fn a_payload_said_to_be_aboard_may_be_found_between_after_all() {
    for (protocol, robot_can) in [(true, true), (true, false), (false, true)] {
        let mut run = said_aboard();
        stays(&mut run, Stays::Refusing);
        let mut source = equipment_port(ProtocolExecutor::Robot);
        source.id = "P-SRC".to_owned();
        source.node_id = "M".to_owned();
        let mut pinned = pinned("p-1");
        pinned.body.finish_midway = protocol;
        let ports = [source, port("P-DST", "B")];
        let world = WorldContext::with_ports(floor(true), Vec::new(), &ports);
        run.core.install_world(world.with_protocols(vec![pinned]));
        if robot_can {
            run.core.finish_midway.insert(run.robot);
        }
        let can = protocol && robot_can;
        assert_eq!(row(&run).can_finish_midway, can);
        let resumed = says(&mut run, Between);
        if !can {
            assert_eq!(resumed, Err(HoldError::NotMidway));
            assert_eq!(step(&run, "pick").state(), TaskState::Completed);
            continue;
        }
        assert_eq!(resumed, Ok(run.robot));
        let pick = step(&run, "pick");
        assert_eq!((pick.state(), pick.attempt()), (TaskState::Pending, 2));
        let spec = run.core.pending_task_spec(pick.id().as_uuid());
        let spec = spec.expect("pending").expect("workable");
        assert!(spec.equipment.expect("work at the port").midway);
    }
}

/// Nothing of the word that was wrong is left on the step that goes out again.
#[test]
fn a_word_taken_back_leaves_nothing_on_the_step() {
    let mut run = said_aboard();
    stays(&mut run, Stays::Started);
    says(&mut run, AtEquipment).expect("it goes on");
    let pick = step(&run, "pick");
    let kept = serde_json::to_value(pick).unwrap();
    for gone in [
        "said_done",
        "done_at_ms",
        "signalled",
        "port_senses",
        "load_agreed",
        "scan_asked",
        "midway",
    ] {
        assert!(kept.get(gone).is_none(), "{gone}: {kept}");
    }
    assert_eq!(pick.aboard_again(), Some(false));
    assert!(!run.core.remembers_payload(run.robot));
}

// ── A robot that has left ───────────────────────────────────────────────

/// Out of the dock, by its own drive or by hand, the robot has the payload as the person
/// said. So it is taken to have where nobody can tell where it stands.
#[test]
fn a_robot_that_left_the_dock_keeps_the_word_it_left_on() {
    let at = |x: f64| {
        move |input: RobotInput| RobotInput {
            position: (x, 0.0),
            ..input
        }
    };
    let unlocalized = |input| RobotInput {
        localized: false,
        ..input
    };
    let silent = |input| RobotInput {
        silent: true,
        ..input
    };
    let places: [(&str, &dyn Fn(RobotInput) -> RobotInput); 5] = [
        ("on the link", &at(12.0)),
        ("just off the node", &at(10.4)),
        ("at the next node", &at(20.0)),
        ("not localized", &unlocalized),
        ("not heard", &silent),
    ];
    for how in STAYS {
        for (name, place) in places {
            let mut run = said_aboard();
            stays(&mut run, how);
            assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
            let input = place(run.input());
            let input = RobotInput {
                available: false,
                ..input
            };
            tick(&mut run.core, &[input]);
            assert_eq!(stopped_in(&run), None, "{how:?}, {name}");
            let before = step(&run, "pick").clone();
            let refused = says(&mut run, AtEquipment);
            assert_eq!(refused, Err(HoldError::PayloadNotAboard), "{name}");
            assert_eq!(says(&mut run, Between), Err(HoldError::NotMidway));
            assert_eq!(step(&run, "pick"), &before, "{name}");
        }
    }
}

/// A pick the robot itself said was done is in doubt for no drive that fails after it.
#[test]
fn a_pick_the_robot_finished_is_not_taken_back() {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    run.until("pick", 1);
    run.does_it();
    stays(&mut run, Stays::Started);
    assert_eq!(stopped_in(&run), None);
    let refused = says(&mut run, AtEquipment);
    assert_eq!(refused, Err(HoldError::PayloadNotAboard));
}

// ── What holds the work ─────────────────────────────────────────────────

/// Refused for a moment, as by a robot that takes its handover, the drive goes out again and
/// nobody is called. Refused for as long as calls a person, the work is held for them.
#[test]
fn a_drive_out_refused_for_a_moment_holds_nothing() {
    for lasts in [false, true] {
        let mut run = said_aboard();
        assert_eq!(refuses(&mut run).len(), 1);
        assert!(refuses(&mut run).is_empty(), "offered again later");
        assert!(run.core.held().is_empty());
        if !lasts {
            run.core.clock.advance(1_000).expect("it runs");
            assert_eq!(next(&mut run).spec.task_type, "navigate");
            completes(&mut run);
            continue;
        }
        for _ in 0..=REFUSAL_ALARM_AFTER_MS / 1_000 {
            run.core.clock.advance(1_000).expect("it runs");
            refuses(&mut run);
        }
        assert_eq!(row(&run).cause, "task_failed");
        assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
        assert!(refuses(&mut run).is_empty(), "a person is waited for");
        let refused = |a: &Alarm| a.code.as_str() == DISPATCH_REFUSED_CODE;
        assert!(!run.core.active_alarms().any(refused));
    }
}

/// A robot that finished its pick and refuses the drive for no reason that tells of its payload
/// is offered it again, and holds nothing.
#[test]
fn a_refused_drive_after_a_pick_the_robot_finished_is_offered_again() {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    run.until("pick", 1);
    run.does_it();
    stays(&mut run, Stays::Refusing);
    assert!(run.core.held().is_empty());
    assert_eq!(next(&mut run).spec.task_type, "navigate");
}

/// The word is in doubt, so the work does not go on by itself on it, as from any pick that
/// stopped: not where the site takes an inference, nor where the sensor reads the payload.
#[test]
fn work_that_stays_in_the_dock_waits_for_a_person_at_every_site() {
    for min_grade in [EvidenceGrade::L1, EvidenceGrade::L2, EvidenceGrade::L3] {
        for load in [None, Some(true)] {
            let mut run = said_aboard();
            run.core.set_site_policy(SitePolicy {
                min_grade,
                ..SitePolicy::default()
            });
            stays(&mut run, Stays::Started);
            let input = RobotInput {
                position: run.at,
                ..sensing(run.robot, 0.0, load)
            };
            for _ in 0..3 {
                tick(&mut run.core, std::slice::from_ref(&input));
            }
            assert_eq!(run.core.held().len(), 1, "{min_grade:?}, {load:?}");
        }
    }
}

// ── Late words and restarts ─────────────────────────────────────────────

/// What another fleet takes back from the ledger of this one.
fn restarted(run: &mut Run) {
    let snapshot = through_the_ledger(&run.core, &[]);
    let mut again = core();
    again.set_host(Box::new(run.host.clone()));
    again.restore(snapshot);
    run.core = again;
}

/// The robot's word of how the try before ended comes late, by event and in its list of
/// finished tasks, before and after the new one went out: that goes on, a restart between or
/// not.
#[test]
fn a_late_end_of_the_try_before_does_not_end_the_new_one() {
    for (restarts, sent) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut run = said_aboard();
        let old = step(&run, "pick").id().as_uuid();
        stays(&mut run, Stays::Started);
        says(&mut run, AtEquipment).expect("it goes on");
        if sent {
            assert_eq!(next(&mut run).spec.task_type, "pick");
        }
        if restarts {
            restarted(&mut run);
        }
        run.says.push(RobotTaskEvent::TaskCompleted {
            robot_id: run.robot,
            task_id: old,
        });
        run.fails(old, HANDSHAKE, None);
        let late = RobotInput {
            reported_completed: vec![old],
            available: false,
            ..run.input()
        };
        tick(&mut run.core, &[late]);
        let pick = step(&run, "pick");
        let ended = [TaskState::Completed, TaskState::Failed];
        assert!(!ended.contains(&pick.state()), "{restarts}, {sent}");
        assert_eq!(pick.attempt(), 2);
        assert!(run.core.held().is_empty());
        completes(&mut run);
    }
}

/// A restart between the hold and the word changes nothing but this: where the robot stands
/// is known only once it is heard, and nothing is taken back before.
#[test]
fn a_restart_keeps_the_word_to_be_taken_back() {
    for how in STAYS {
        for found in [AtEquipment, OnRobot] {
            let mut run = said_aboard();
            stays(&mut run, how);
            restarted(&mut run);
            assert_eq!(stopped_in(&run), None);
            let refused = says(&mut run, AtEquipment);
            assert_eq!(refused, Err(HoldError::PayloadNotAboard));
            run.tick();
            assert_eq!(stopped_in(&run).as_deref(), Some("pick"), "{how:?}");
            assert_eq!(says(&mut run, found), Ok(run.robot));
            let kind = if found == OnRobot { "navigate" } else { "pick" };
            assert_eq!(next(&mut run).spec.task_type, kind);
            completes(&mut run);
        }
    }
}

/// Wrong a second time, the word is taken back a second time.
#[test]
fn a_word_may_be_taken_back_again() {
    let mut run = said_aboard();
    stays(&mut run, Stays::Refusing);
    says(&mut run, AtEquipment).expect("it goes on");
    stops_in(&mut run, "pick");
    says(&mut run, OnRobot).expect("it goes on");
    stays(&mut run, Stays::Refusing);
    says(&mut run, AtEquipment).expect("it goes on");
    let again = next(&mut run).spec;
    assert_eq!((again.task_type.as_str(), again.attempt), ("pick", 3));
    completes(&mut run);
}

// ── A drop said to be done ──────────────────────────────────────────────

/// A drop with work after it is taken back as a pick is. The robot that does not come out
/// may have the payload still, so the order is not failed as one that has put it down.
#[test]
fn a_payload_said_to_be_put_down_may_be_found_aboard_after_all() {
    for how in STAYS {
        for found in [Some(OnRobot), Some(AtEquipment), None] {
            let mut run = said_put_down();
            stays(&mut run, how);
            assert_eq!(stopped_in(&run).as_deref(), Some("drop"), "{how:?}");
            assert!(row(&run).stopped_step_done, "{how:?}: done by their word");
            assert_eq!(row(&run).judgement, "unknown");
            let mission = run.mission();
            let input = run.input();
            let resumed = run.core.resume_from(mission, found, &[input]);
            assert_eq!(resumed, Ok(run.robot));
            let sent = next(&mut run).spec;
            if found == Some(OnRobot) {
                assert_eq!((sent.task_type.as_str(), sent.attempt), ("drop", 2));
                assert!(matches!(sent.load, LoadAboard::Laden(_)));
            } else {
                assert_eq!(sent.task_type, "navigate", "{how:?}, {found:?}");
            }
            completes(&mut run);
        }
    }
}

/// Out of the dock, the robot has put the payload down as the person said: a drive that fails
/// then ends the order as before.
#[test]
fn a_robot_that_left_its_drop_behind_fails_its_order() {
    let mut run = said_put_down();
    run.tick();
    let (drive, _) = run.on.take().expect("the drive");
    run.at = (15.0, 0.0);
    run.fails(drive, "blocked", None);
    run.tick();
    assert!(run.core.held().is_empty());
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Failed);
    let target = Some("P-DST".to_owned());
    let there = HostPayloadLocation::Destination { target };
    assert_eq!(end.payload_location, Some(there));
}

// ── A withdrawal refused, and a limit that passes ───────────────────────

/// Refused a withdrawal, the work waits for a new place, held in the dock its robot does not
/// come out of. The person who finds the payload at the equipment has it go on all the same.
#[test]
fn a_word_is_taken_back_from_work_whose_withdrawal_was_refused() {
    for before in [false, true] {
        for on_cancel in [LadenCancel::RefuseContinue, LadenCancel::RefuseWait] {
            let mut run = said_aboard_in(core_of(on_cancel, true));
            if before {
                run.host.cancel_request(ORDER, "m-1");
            }
            if before && on_cancel == LadenCancel::RefuseWait {
                refuses(&mut run);
                refuses(&mut run);
            } else {
                stays(&mut run, Stays::Refusing);
            }
            if !before {
                run.host.cancel_request(ORDER, "m-1");
                refuses(&mut run);
            }
            let waits = before && on_cancel == LadenCancel::RefuseWait;
            let cause = &run.core.held().values().next().expect("held").cause;
            assert_eq!(*cause == EndReason::UpstreamCancel, waits);
            assert_eq!(stopped_in(&run).as_deref(), Some("pick"), "{on_cancel:?}");
            assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
            assert_eq!(next(&mut run).spec.task_type, "pick", "{on_cancel:?}");
            completes(&mut run);
        }
    }
}

/// The limit passes while the work is held: gone on with, the payload is picked up again and
/// the order ends overdue, as after any pick that stopped. Held for the limit itself, it is
/// settled.
#[test]
fn a_word_is_taken_back_from_work_whose_limit_has_passed() {
    let limited = || {
        let mut core = core();
        declare_pallet(&mut core, Some(3_600));
        said_aboard_in(core)
    };
    let mut run = limited();
    stays(&mut run, Stays::Refusing);
    run.core.clock.advance(3_600_000).expect("the limit passes");
    refuses(&mut run);
    assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
    assert_eq!(says(&mut run, AtEquipment), Ok(run.robot));
    assert_eq!(next(&mut run).spec.task_type, "pick");
    let end = run.runs_to_its_end();
    assert_eq!(end.end_reason, Some(HostEndReason::DeadlineExceeded));

    let mut run = limited();
    run.core.clock.advance(3_600_000).expect("the limit passes");
    refuses(&mut run);
    assert!(!row(&run).can_resume);
    let before = step(&run, "pick").clone();
    assert_eq!(says(&mut run, AtEquipment), Err(HoldError::NotResumable));
    assert_eq!(step(&run, "pick"), &before);
}
