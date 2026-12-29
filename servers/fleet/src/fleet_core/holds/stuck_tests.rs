//! Work whose payload is, or may be, aboard and that does not go out to its robot. The
//! upstream may not withdraw such an order, so there is always a way for a person to end it:
//! what does not come by itself holds the work after a while, and a person may have any other
//! held.

use super::super::refused_cancels::tests::{ORDER, Run, core_of, floor, port};
use super::super::tests::{
    equipment_port, handshake_report, loader, pinned, pinned_steps_order, through_the_ledger, tick,
    with_serial,
};
use super::super::{
    AlarmGrade, DRIVE_STALLED_CODE, EndReason, EvidenceGrade, FleetCore, HostOrderState, Interrupt,
    LadenCancel, ORDER_BEHIND_IDLE_CODE, Overrides, PORT_PROTOCOL_MISSING_CODE, ParkMove,
    ProtocolExecutor, ROBOT_PIO_MISSING_CODE, ROUTE_UNAVAILABLE_CODE, RobotFaultState, RobotInput,
    Settlement, SitePolicy, Uuid, WorldContext,
};
use super::word_tests::{AND_AWAY, PICK_AND_DROP, completes, next, row, says, stopped_in};
use crate::payload_hold::HoldRefusal;
use crate::payload_hold::PayloadFound::{AtEquipment, OnRobot};
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::{HANDSHAKE, capability};
use probe_host_interface::{
    HostCancelRefusalReason, HostEndReason, HostPayloadLocation, HostStepKind,
};

const MINUTE_MS: u64 = 60_000;
/// The clock moves on by a second a step, the tick's own time included.
const STEP_MS: u64 = 1_000;

fn core() -> FleetCore {
    core_of(LadenCancel::RefuseContinue, true)
}

/// How the robot reports itself in a tick.
type As = fn(RobotInput) -> RobotInput;

const WELL: As = |input| input;
const STOPPED: As = |input| RobotInput {
    available: false,
    reported_fault: RobotFaultState::EmergencyStop,
    ..input
};
const FAULTED: As = |input| RobotInput {
    available: false,
    reported_fault: RobotFaultState::Fault,
    ..input
};
const SILENT: As = |input| RobotInput {
    available: false,
    silent: true,
    ..input
};
const LOST: As = |input| RobotInput {
    available: false,
    localized: false,
    ..input
};
const ASTRAY: As = |input| RobotInput {
    position: (10.0, 40.0),
    ..input
};
const BY_HAND: As = |input| RobotInput {
    available: false,
    automatic: false,
    ..input
};
const WITH_RADIO: As = |mut input| {
    input.capabilities.add(capability::PIO_RF);
    input
};

/// Lets `ms` go by, the robot as `robot` has it and at nothing it is sent. Returns how much
/// was sent.
fn stands(run: &mut Run, ms: u64, robot: As) -> usize {
    let mut sent = 0;
    for _ in 0..ms / STEP_MS {
        let on = STEP_MS - run.core.tick_interval_ms();
        run.core.clock.advance(on).expect("it runs");
        let input = robot(run.input());
        sent += tick(&mut run.core, &[input]).dispatches.len();
    }
    sent
}

/// The kind of what the robot, as `robot` has it, is sent within a few ticks.
fn sent_next(run: &mut Run, robot: As) -> Option<String> {
    (0..4).find_map(|_| {
        let input = robot(run.input());
        let sent = tick(&mut run.core, &[input]).dispatches.pop();
        sent.map(|sent| sent.spec.task_type)
    })
}

fn is_held(run: &Run) -> bool {
    !run.core.held().is_empty()
}

fn standing(run: &Run, code: &str) -> Option<AlarmGrade> {
    let mut alarms = run.core.active_alarms();
    alarms.find(|a| a.code.as_str() == code).map(|a| a.grade)
}

/// A person asks for the work to be held. Returns the tasks its robot is told to stop.
fn asks(run: &mut Run, robot: As) -> Result<usize, HoldRefusal> {
    let says = run.says.clone();
    let input = robot(run.input());
    run.says = says;
    let mission = run.mission();
    let held = run.core.hold_by_person(mission, &[input]);
    held.map(|(robot, stops)| {
        assert_eq!(robot, run.robot);
        stops.len()
    })
}

/// The upstream asks for the order back, and is refused as its payload may be aboard.
fn may_not_be_withdrawn(run: &mut Run, robot: As) {
    run.host.cancel_request(ORDER, "m-1");
    let input = robot(run.input());
    tick(&mut run.core, &[input]);
    let told = run.host.status_of(ORDER).expect("told");
    let refusal = told.cancel_refusal.expect("refused").reason;
    let of_payload = [
        HostCancelRefusalReason::PayloadAboard,
        HostCancelRefusalReason::PayloadMayBeAboard,
    ];
    assert!(of_payload.contains(&refusal), "{refusal:?}");
}

/// A person takes the payload away and says so: the order ends, and the robot is free.
fn settles(run: &mut Run, reason: HostEndReason) {
    let mission = run.mission();
    let place = Settlement::Elsewhere {
        place: "floor".to_owned(),
    };
    run.core.settle_held(mission, &place).expect("settled");
    run.tick();
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(reason));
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

/// The robot has done its `nth` step of `kind`.
fn after(steps: &[(HostStepKind, &str)], kind: &str, nth: usize) -> Run {
    let mut run = Run::of(core(), steps);
    run.until(kind, nth);
    run.does_it();
    run
}

/// The robot has its payload and is to drive to the destination.
fn picked() -> Run {
    after(&PICK_AND_DROP, "pick", 1)
}

/// Has the port `id` at `node` run a protocol over a radio, whose body the world carries where
/// `has_body`.
fn asks_for_a_radio(run: &mut Run, id: &str, node: &str, has_body: bool) {
    let mut asks = equipment_port(ProtocolExecutor::Robot);
    asks.id = id.to_owned();
    asks.node_id = node.to_owned();
    let others = [("P-SRC", "M"), ("P-DST", "B")];
    let others = others.iter().filter(|(other, _)| *other != id);
    let mut ports: Vec<_> = others.map(|(id, node)| port(id, node)).collect();
    ports.push(asks);
    let bodies = if has_body {
        vec![pinned("p-1")]
    } else {
        Vec::new()
    };
    let world = WorldContext::with_ports(floor(true), Vec::new(), &ports);
    run.core.install_world(world.with_protocols(bodies));
}

fn shut(run: &mut Run, links: &[&str]) {
    let shut = links.iter().map(|link| ("link", *link, false));
    run.core.set_overrides(Overrides::from_wire(shut));
}

// ── What does not come by itself ────────────────────────────────────────

/// The robot stands at the port with no radio for it, to pick there or to drop.
fn without_the_radio(kind: &str) -> Run {
    let nth = if kind == "pick" { 1 } else { 2 };
    let mut run = after(&PICK_AND_DROP, "navigate", nth);
    let (port, node) = if kind == "pick" {
        ("P-SRC", "M")
    } else {
        ("P-DST", "B")
    };
    asks_for_a_radio(&mut run, port, node, true);
    run
}

fn without_a_way() -> Run {
    let mut run = picked();
    shut(&mut run, &["MB"]);
    run
}

/// A robot with no radio for the port, or no way to its destination, gets neither by waiting:
/// after a minute the work is held, with the alarm that said so, and that is down. A person
/// settles it, or has it go on once they have seen to it.
#[test]
fn work_that_waits_for_what_does_not_come_by_itself_is_held_after_a_minute() {
    let cases: [(&dyn Fn() -> Run, &str, &str); 3] = [
        (
            &|| without_the_radio("pick"),
            "pick",
            ROBOT_PIO_MISSING_CODE,
        ),
        (
            &|| without_the_radio("drop"),
            "drop",
            ROBOT_PIO_MISSING_CODE,
        ),
        (&without_a_way, "navigate", ROUTE_UNAVAILABLE_CODE),
    ];
    for (run, kind, code) in cases {
        for settled in [true, false] {
            let mut run = run();
            assert_eq!(stands(&mut run, MINUTE_MS, WELL), 0, "{kind}");
            assert!(!is_held(&run), "{kind}: 59 s");
            assert!(standing(&run, code).is_some(), "{kind}");
            may_not_be_withdrawn(&mut run, WELL);
            assert_eq!(stands(&mut run, 2 * STEP_MS, WELL), 0);
            assert_eq!(row(&run).blocked_by.as_deref(), Some(code), "{kind}");
            assert_eq!(row(&run).cause, "task_failed");
            assert_eq!(row(&run).refused_reason, None);
            assert_eq!(standing(&run, code), None, "{kind}: the hold says it");
            if settled {
                settles(&mut run, HostEndReason::TaskFailed);
                continue;
            }
            // Seen to, it still waits for the person.
            run.core.set_overrides(Overrides::default());
            run.core.set_site_policy(SitePolicy {
                min_grade: EvidenceGrade::L3,
                on_cancel: LadenCancel::RefuseContinue,
                ..SitePolicy::default()
            });
            assert_eq!(stands(&mut run, 5 * STEP_MS, WITH_RADIO), 0, "{kind}");
            let mission = run.mission();
            assert_eq!(run.core.resume_held(mission), Ok(run.robot));
            let sent = sent_next(&mut run, WITH_RADIO);
            assert_eq!(sent.as_deref(), Some(kind));
        }
    }
}

/// A person who has moved the payload by hand says so of the step the robot could not start.
#[test]
fn a_step_that_never_went_out_is_done_by_the_word_of_a_person() {
    for (kind, found, sent) in [
        ("pick", OnRobot, Some("navigate")),
        ("pick", AtEquipment, None),
        ("drop", AtEquipment, None),
    ] {
        let mut run = without_the_radio(kind);
        stands(&mut run, MINUTE_MS + 2 * STEP_MS, WELL);
        assert_eq!(stopped_in(&run).as_deref(), Some(kind));
        assert!(!row(&run).stopped_step_done);
        assert_eq!(says(&mut run, found), Ok(run.robot), "{kind}");
        if kind == "drop" {
            completes(&mut run);
            continue;
        }
        let next = sent_next(&mut run, WELL);
        assert_eq!(next.as_deref(), sent, "{kind}, {found:?}");
    }
}

/// What a sensor reads aboard a robot that could not start its pick is not known to be of its
/// order.
#[test]
fn a_pick_that_never_went_out_is_not_done_by_a_reading_either() {
    let mut run = without_the_radio("pick");
    stands(&mut run, MINUTE_MS + 2 * STEP_MS, WELL);
    let loaded: As = |input| RobotInput {
        reported_load: Some(true),
        ..input
    };
    stands(&mut run, 3 * STEP_MS, loaded);
    assert_eq!(row(&run).judgement, "unknown");
}

/// Nor is it where a person had the work held before its pick went out. They are asked where the
/// payload is, and only their word has the pick be done.
#[test]
fn a_pick_held_by_a_person_before_it_went_out_is_done_by_their_word_only() {
    let loaded: As = |input| RobotInput {
        reported_load: Some(true),
        ..BY_HAND(input)
    };
    for (found, sent) in [
        (Some(OnRobot), "navigate"),
        (Some(AtEquipment), "pick"),
        (None, "pick"),
    ] {
        let mut run = after(&PICK_AND_DROP, "navigate", 1);
        stands(&mut run, 10 * STEP_MS, BY_HAND);
        assert_eq!(asks(&mut run, BY_HAND), Ok(0));
        assert_eq!(row(&run).blocked_by, None);
        stands(&mut run, 3 * STEP_MS, loaded);
        assert_eq!(row(&run).judgement, "unknown");
        assert_eq!(stopped_in(&run).as_deref(), Some("pick"));
        assert!(!row(&run).stopped_step_done);
        let mission = run.mission();
        let input = run.input();
        let resumed = run.core.resume_from(mission, found, &[input]);
        assert_eq!(resumed, Ok(run.robot), "{found:?}");
        assert_eq!(
            sent_next(&mut run, WELL).as_deref(),
            Some(sent),
            "{found:?}"
        );
    }
}

/// With nothing aboard the upstream may withdraw the order, and the work is not held.
#[test]
fn work_with_nothing_aboard_waits_on() {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    shut(&mut run, &["AM"]);
    stands(&mut run, 5 * MINUTE_MS, WELL);
    assert!(!is_held(&run));
}

/// A way that is only taken, by a robot that stands on it, comes free: that time is not
/// counted, and nor is any in which the robot could not have gone.
#[test]
fn a_way_that_is_taken_is_waited_for() {
    let mut run = Run::of(core_of(LadenCancel::RefuseContinue, false), &PICK_AND_DROP);
    run.until("pick", 1);
    run.does_it();
    // It found no wait node to go to, and nothing moves it.
    let other = Uuid::new_v4();
    let at = "B".to_owned();
    run.core.stood_in_the_way.insert(other, at);
    for _ in 0..5 * MINUTE_MS / STEP_MS {
        let on = STEP_MS - run.core.tick_interval_ms();
        run.core.clock.advance(on).expect("it runs");
        let idle = with_serial(loader(other, 20.0), "R-2");
        let inputs = [run.input(), idle];
        let sent = tick(&mut run.core, &inputs).dispatches;
        assert!(sent.is_empty(), "{sent:?}");
    }
    assert!(standing(&run, ORDER_BEHIND_IDLE_CODE).is_some());
    assert!(!is_held(&run));

    let mut run = without_a_way();
    stands(&mut run, 40 * STEP_MS, WELL);
    stands(&mut run, 5 * MINUTE_MS, STOPPED);
    stands(&mut run, 15 * STEP_MS, WELL);
    assert!(!is_held(&run), "55 s of having no way");
    stands(&mut run, 10 * STEP_MS, WELL);
    assert!(is_held(&run));
}

/// A way found in between begins the count anew.
#[test]
fn a_way_found_in_between_begins_the_count_anew() {
    let mut run = without_a_way();
    stands(&mut run, 50 * STEP_MS, WELL);
    run.core.set_overrides(Overrides::default());
    let input = run.input();
    let sent = tick(&mut run.core, &[input]).dispatches.remove(0);
    run.core.dispatch_not_taken(sent.task_uuid, run.robot);
    shut(&mut run, &["MB"]);
    stands(&mut run, 50 * STEP_MS, WELL);
    assert!(!is_held(&run));
    stands(&mut run, 15 * STEP_MS, WELL);
    assert!(is_held(&run));
}

// ── What a person asks for ──────────────────────────────────────────────

/// Whether the console is told to offer the hold.
fn offered(run: &Run) -> bool {
    let mission = run.core.missions()[0].id();
    run.core.can_hold(mission)
}

/// Work that goes on is never offered to be held, between two of its steps neither.
#[test]
fn work_that_goes_on_is_not_offered_to_be_held() {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    let mut done = 0;
    for _ in 0..40 {
        run.tick();
        if run.core.missions().is_empty() {
            break;
        }
        assert!(!offered(&run), "after {done} steps");
        if run.on.is_some() {
            run.does_it();
            done += 1;
        }
    }
    assert!(done >= 4, "there, the pick, there, the drop: {done}");
}

/// Nothing holds the work by itself where its robot may come back to it, and a person who will
/// not wait has it held. It does not go on by itself then, whatever the robot says.
#[test]
fn whatever_keeps_loaded_work_waiting_a_person_may_have_it_held() {
    let switched_off = || {
        let mut run = picked();
        let robot = run.robot.to_string();
        let off = [("robot", robot.as_str(), false)];
        run.core.set_overrides(Overrides::from_wire(off));
        run
    };
    let without_the_protocol = || {
        let mut run = after(&PICK_AND_DROP, "navigate", 2);
        asks_for_a_radio(&mut run, "P-DST", "B", false);
        run
    };
    let cases: [(&str, &dyn Fn() -> Run, As); 8] = [
        ("emergency stop", &picked, STOPPED),
        ("fault", &picked, FAULTED),
        ("not heard", &picked, SILENT),
        ("not localized", &picked, LOST),
        ("off the network", &picked, ASTRAY),
        ("taken over", &picked, BY_HAND),
        ("switched off", &switched_off, WELL),
        ("no protocol", &without_the_protocol, WITH_RADIO),
    ];
    for (name, run, robot) in cases {
        for settled in [true, false] {
            let mut run = run();
            run.core.set_site_policy(SitePolicy {
                min_grade: EvidenceGrade::L3,
                on_cancel: LadenCancel::RefuseContinue,
                ..SitePolicy::default()
            });
            assert_eq!(stands(&mut run, 10 * MINUTE_MS, robot), 0, "{name}");
            assert!(!is_held(&run), "{name}: it may go on by itself");
            assert!(offered(&run), "{name}");
            may_not_be_withdrawn(&mut run, robot);

            assert_eq!(asks(&mut run, robot), Ok(0), "{name}");
            assert_eq!(row(&run).cause, "held_by_person", "{name}");
            assert_eq!(asks(&mut run, robot), Err(HoldRefusal::AlreadyHeld));
            assert_eq!(stands(&mut run, 1_000, robot), 0, "{name}");
            assert!(!offered(&run), "{name}: it is held");
            let blocked = (name == "no protocol").then_some(PORT_PROTOCOL_MISSING_CODE);
            assert_eq!(row(&run).blocked_by.as_deref(), blocked, "{name}");
            run.core.set_overrides(Overrides::default());
            assert_eq!(stands(&mut run, MINUTE_MS, WELL), 0, "{name}");
            assert!(is_held(&run), "{name}: a person is waited for");
            if settled {
                settles(&mut run, HostEndReason::OperatorCancel);
                continue;
            }
            let mission = run.mission();
            assert_eq!(run.core.resume_held(mission), Ok(run.robot), "{name}");
            if blocked.is_none() {
                completes(&mut run);
            }
        }
    }
}

/// A robot at its work is not stopped by this: an emergency stop is for that. Nor is work held
/// that ends some other way.
#[test]
fn work_that_needs_no_hold_is_not_held() {
    let unknown = core().hold_by_person(Uuid::new_v4(), &[]);
    assert_eq!(unknown, Err(HoldRefusal::Unknown));

    let mut run = Run::of(core(), &AND_AWAY);
    assert_eq!(stands(&mut run, STEP_MS, STOPPED), 0);
    assert_eq!(asks(&mut run, WELL), Err(HoldRefusal::NothingAboard));
    for (kind, nth, refusal) in [
        ("navigate", 1, HoldRefusal::NothingAboard),
        ("pick", 1, HoldRefusal::AtWork),
        ("navigate", 2, HoldRefusal::AtWork),
        ("drop", 1, HoldRefusal::AtWork),
        ("navigate", 3, HoldRefusal::NothingAboard),
    ] {
        let mut run = Run::of(core(), &AND_AWAY);
        run.until(kind, nth);
        for robot in [WELL, STOPPED, BY_HAND] {
            assert_eq!(asks(&mut run, robot), Err(refusal), "{kind} {nth}");
        }
        completes(&mut run);
        assert_eq!(asks(&mut run, WELL), Err(HoldRefusal::Unknown));
    }

    // Sent, its answer still to come, the robot may have it.
    let mut run = picked();
    let input = run.input();
    let sent = tick(&mut run.core, &[input]).dispatches.remove(0);
    let awaited = [(sent.task_uuid, run.robot)].into();
    run.core.set_awaited_answers(awaited);
    assert_eq!(asks(&mut run, WELL), Err(HoldRefusal::AtWork));

    // Taken away, it waits for the word of its robot.
    let mut run = Run::new(LadenCancel::AcceptHold);
    run.until("navigate", 1);
    run.host.cancel_request(ORDER, "m-1");
    let input = run.input();
    tick(&mut run.core, &[input]);
    assert_eq!(asks(&mut run, WELL), Err(HoldRefusal::BeingCancelled));
}

/// A robot nobody hears may be at the work, or lost with it: a person who has found it has the
/// work held. It is told to stop once it is heard, and what it did meanwhile is taken.
#[test]
fn work_of_a_robot_nobody_hears_is_held_while_it_may_be_at_it() {
    for finished in [false, true] {
        let mut run = Run::of(core(), &AND_AWAY);
        run.until("drop", 1);
        let (drop, _) = run.on.clone().expect("on it");
        stands(&mut run, MINUTE_MS, SILENT);
        assert!(
            offered(&run),
            "nothing else ends it while the robot is lost"
        );
        may_not_be_withdrawn(&mut run, SILENT);
        assert_eq!(asks(&mut run, SILENT), Ok(1), "its cancel goes out");
        assert_eq!(row(&run).judgement, "unknown");
        if finished {
            run.does_it();
            let input = run.input();
            tick(&mut run.core, &[input]);
            assert!(!is_held(&run), "its payload is put down");
            let end = run.host.status_of(ORDER).expect("told");
            assert_eq!(end.state, HostOrderState::Failed);
            assert_eq!(end.end_reason, Some(HostEndReason::OperatorCancel));
            let at_the_destination = matches!(
                &end.payload_location,
                Some(HostPayloadLocation::Destination { target }) if target.as_deref() == Some("P-DST")
            );
            assert!(at_the_destination, "{:?}", end.payload_location);
            continue;
        }
        let input = run.input();
        let told = tick(&mut run.core, &[input]).interrupts;
        let stop = Interrupt::CancelTask { task_id: drop };
        assert!(told.iter().any(|i| i.interrupt == stop), "{told:?}");
        run.on = None;
        let report = handshake_report(TransferPhase::Before, PayloadHolder::Robot);
        run.fails(drop, HANDSHAKE, Some(report));
        assert_eq!(stands(&mut run, 5 * STEP_MS, WELL), 0);
        assert_eq!(row(&run).judgement, "present");
        let mission = run.mission();
        assert_eq!(run.core.resume_held(mission), Ok(run.robot));
        assert_eq!(next(&mut run).spec.task_type, "drop");
        completes(&mut run);
    }
}

/// The hold outlives the fleet it was asked of.
#[test]
fn a_hold_a_person_asked_for_outlives_the_fleet() {
    let mut run = picked();
    stands(&mut run, MINUTE_MS, STOPPED);
    assert_eq!(asks(&mut run, STOPPED), Ok(0));
    let before = row(&run);
    restarted(&mut run);
    assert_eq!(row(&run).cause, before.cause);
    assert_eq!(stands(&mut run, MINUTE_MS, WELL), 0);
    let hold = run.core.held().values().next().expect("held");
    assert_eq!(hold.cause, EndReason::HeldByPerson);
    settles(&mut run, HostEndReason::OperatorCancel);

    let mut run = without_a_way();
    stands(&mut run, MINUTE_MS + 2 * STEP_MS, WELL);
    restarted(&mut run);
    let kept = row(&run).blocked_by;
    assert_eq!(kept.as_deref(), Some(ROUTE_UNAVAILABLE_CODE));
    assert_eq!(stands(&mut run, MINUTE_MS, WELL), 0);
    settles(&mut run, HostEndReason::TaskFailed);
}

// ── A loaded robot that stands and says nothing ─────────────────────────

/// People have a loaded robot, or the site switched it off, and its work waits: no alarm of the
/// robot's says so, and after the time a robot may stand with a move the fleet's own does. That
/// people have a robot is no alarm in itself, and one its own alarm names is not named twice.
#[test]
fn a_loaded_robot_whose_work_waits_for_it_is_told_of() {
    for (robot, off, told) in [
        (BY_HAND, false, true),
        (WELL, true, true),
        (LOST, false, true),
        (STOPPED, false, false),
        (SILENT, false, false),
    ] {
        let mut run = picked();
        if off {
            let id = run.robot.to_string();
            let off = [("robot", id.as_str(), false)];
            run.core.set_overrides(Overrides::from_wire(off));
        }
        stands(&mut run, 25 * STEP_MS, robot);
        assert_eq!(standing(&run, DRIVE_STALLED_CODE), None, "for a moment");
        stands(&mut run, 60 * MINUTE_MS, robot);
        let grade = told.then_some(AlarmGrade::Warning);
        assert_eq!(standing(&run, DRIVE_STALLED_CODE), grade);
        run.core.set_overrides(Overrides::default());
        completes(&mut run);
        assert_eq!(standing(&run, DRIVE_STALLED_CODE), None);
    }
    // With nothing aboard, before its pick or after its drop, its order may be withdrawn.
    let with_nothing_aboard: [fn() -> Run; 2] = [
        || Run::of(core(), &AND_AWAY),
        || after(&AND_AWAY, "drop", 1),
    ];
    for run in with_nothing_aboard {
        let mut run = run();
        stands(&mut run, 5 * MINUTE_MS, BY_HAND);
        assert_eq!(standing(&run, DRIVE_STALLED_CODE), None);
    }
}

/// A robot with a payload aboard and an order to put it down, of which nothing went out yet.
fn yet_to_put_down() -> Run {
    let mut core = core();
    let robot = Uuid::new_v4();
    core.settle_payload(robot, true).expect("nothing under way");
    let steps = vec![(HostStepKind::Drop, "P-DST")];
    let host = pinned_steps_order(&mut core, ORDER, "R-1", steps);
    let mut run = Run::over(core, host);
    run.robot = robot;
    run
}

/// An order that begins by putting down what is aboard may not be withdrawn before anything of
/// it went out either, so a person may have it held then as well, and is told that it waits.
#[test]
fn an_order_yet_to_put_down_what_is_aboard_may_be_held_and_is_told_of() {
    for (name, robot, told) in [
        ("taken over", BY_HAND, true),
        ("not localized", LOST, true),
        ("emergency stop", STOPPED, false),
        ("not heard", SILENT, false),
    ] {
        let mut run = yet_to_put_down();
        // Known to be there, or the order would be refused.
        stands(&mut run, STEP_MS, BY_HAND);
        assert_eq!(stands(&mut run, MINUTE_MS, robot), 0, "{name}");
        assert!(offered(&run), "{name}");
        let grade = told.then_some(AlarmGrade::Warning);
        assert_eq!(standing(&run, DRIVE_STALLED_CODE), grade, "{name}");
        may_not_be_withdrawn(&mut run, robot);
        assert_eq!(asks(&mut run, robot), Ok(0), "{name}");
        assert_eq!(row(&run).judgement, "present", "{name}");
        stands(&mut run, STEP_MS, robot);
        assert!(!offered(&run), "{name}: it is held");
        assert_eq!(standing(&run, DRIVE_STALLED_CODE), None, "{name}");
        settles(&mut run, HostEndReason::OperatorCancel);
    }
}

/// With nothing aboard yet, an order that has not begun may be withdrawn, and is not offered.
#[test]
fn an_order_yet_to_pick_is_not_offered_to_be_held() {
    let mut run = Run::of(core(), &PICK_AND_DROP);
    stands(&mut run, 5 * MINUTE_MS, BY_HAND);
    assert!(!offered(&run));
    assert_eq!(standing(&run, DRIVE_STALLED_CODE), None);
}

/// Held, the work waits for a person and not for the robot: the hold's alarm says so.
#[test]
fn a_loaded_robot_whose_work_is_held_is_not_told_of_twice() {
    let mut run = picked();
    stands(&mut run, MINUTE_MS, BY_HAND);
    assert!(standing(&run, DRIVE_STALLED_CODE).is_some());
    assert_eq!(asks(&mut run, BY_HAND), Ok(0));
    stands(&mut run, STEP_MS, BY_HAND);
    assert_eq!(standing(&run, DRIVE_STALLED_CODE), None);
}

/// A loaded robot on a move of the fleet's own, out of the way of others, takes no work either.
/// It has a way all the same, and blocked on it for long it is in danger as any other.
#[test]
fn a_loaded_robot_blocked_on_the_fleets_own_move_rises_to_danger() {
    let mut run = picked();
    let task = Uuid::new_v4();
    let way = vec!["M".to_owned(), "W".to_owned()];
    run.core.take_route(run.robot, task, way, (10.0, 0.0));
    let aside = ParkMove {
        task,
        node: "W".to_owned(),
        accepted: true,
        keeps_off_ends: false,
        aside: true,
    };
    run.core.wait_moves.insert(run.robot, aside);
    run.on = Some((task, "navigate".to_owned()));
    stands(&mut run, 30 * MINUTE_MS, WELL);
    let grade = standing(&run, DRIVE_STALLED_CODE);
    assert_eq!(grade, Some(AlarmGrade::Danger));
}
