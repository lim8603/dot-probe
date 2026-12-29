//! A robot that took on another payload than its order names, or one nobody could
//! read, is held with it until it is said where that goes, or which it is.

use std::collections::BTreeMap;

use probe_alarm::AlarmCode;
use probe_fleet_interface::{ScanMoment, ScanReport, ScanSource};
use probe_host_interface::HostStepKind::{Drop, Pick};
use probe_host_interface::{
    HostEndReason, HostIdentityState, HostOrderState, HostPayloadIdentity, HostPayloadLocation,
    OrderStatusReport,
};

use super::super::refused_cancels::tests::{ORDER, Run, core_of, floor, port};
use super::super::tests::{through_the_ledger, tick};
use super::super::{
    EndReason, FleetCore, HeldOutcome, Hold, HoldError, Interrupt, LadenCancel, OrderKey,
    OrderState, RobotInput, Settlement, SitePolicy, TickDecision, Uuid,
};
use super::{PAYLOAD_ID_MISMATCH_CODE, PAYLOAD_ID_UNREAD_CODE};
use crate::order::OrderSource;
use crate::payload_fit::{DeclaredPayload, PayloadFacts};
use crate::site_policy::OnMismatch;

pub(super) const WRONG: Option<&str> = Some("C-2");
pub(super) const NAMED: Option<&str> = Some("C-1");

pub(super) fn core_with(on_mismatch: OnMismatch, waits: bool) -> FleetCore {
    let mut core = core_of(LadenCancel::RefuseContinue, waits);
    let ports = [port("P-SRC", "M"), port("P-DST", "B"), port("P-NEW", "A")];
    core.set_world_with_ports(floor(waits), Vec::new(), &ports);
    core.set_site_policy(SitePolicy {
        on_mismatch,
        ..SitePolicy::default()
    });
    declare(&mut core, Some(ScanSource::Barcode), None);
    core
}

/// Declares the payload the orders carry: what its identifier is read from, and how long it
/// may stay exposed (s).
pub(super) fn declare(
    core: &mut FleetCore,
    scan_by: Option<ScanSource>,
    max_exposure_secs: Option<u64>,
) {
    let pallet = DeclaredPayload {
        max_exposure_secs,
        scan_by,
        ..DeclaredPayload::default()
    };
    core.set_payload_facts(PayloadFacts {
        declared: Some([("pallet".to_owned(), pallet)].into()),
        ..PayloadFacts::default()
    });
}

pub(super) fn run_of(on_mismatch: OnMismatch, waits: bool, payload_id: Option<&str>) -> Run {
    let steps = [(Pick, "P-SRC"), (Drop, "P-DST")];
    Run::naming(core_with(on_mismatch, waits), &steps, payload_id)
}

pub(super) fn run() -> Run {
    run_of(OnMismatch::Wait, true, NAMED)
}

pub(super) fn reading(task: Uuid, id: Option<&str>) -> ScanReport {
    ScanReport {
        task_id: task,
        attempt: 1,
        slot: None,
        id: id.map(str::to_owned),
        source: Some(ScanSource::Barcode),
        tries: 3,
        moment: ScanMoment::Seated,
    }
}

/// Runs to the pick and has it read `id` as it ends, both in one report. Returns what
/// that tick decided.
pub(super) fn picks_and_reads(run: &mut Run, id: Option<&str>) -> TickDecision {
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.reads = Some(reading(pick, id));
    run.does_it();
    run.tick()
}

/// Whether any drive that went out in `decision` goes to the destination.
pub(super) fn sets_out_for_the_destination(run: &Run, decision: &TickDecision) -> bool {
    decision
        .dispatches
        .iter()
        .any(|d| run.core.drive_target(run.robot, d.task_uuid).as_deref() == Some("B"))
}

pub(super) fn standing(run: &Run, code: &str) -> Option<BTreeMap<String, String>> {
    let order = run.core.orders()[0].order().id().to_string();
    let alarm = run.core.alarms.get(&AlarmCode::new(code), &order);
    alarm.map(|a| a.params.clone())
}

fn last(run: &Run) -> OrderStatusReport {
    run.host.status_of(ORDER).expect("a report")
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "compared with what a report may leave out"
)]
pub(super) fn identity(
    expected: Option<&str>,
    scanned: Option<&str>,
    state: HostIdentityState,
) -> Option<HostPayloadIdentity> {
    Some(HostPayloadIdentity {
        expected: expected.map(str::to_owned),
        scanned: scanned.map(str::to_owned),
        state: Some(state),
    })
}

pub(super) fn hold(run: &Run) -> &Hold {
    run.core.held().values().next().expect("held")
}

pub(super) fn sends_to(run: &mut Run, to: &str) -> Option<Uuid> {
    let inputs = [run.input()];
    let key = OrderKey::External {
        source: OrderSource::Mes,
        external_id: ORDER.to_owned(),
    };
    let change = run.core.change_destination(&key, to, None, &inputs);
    change.expect("taken").went_on
}

/// A person sends the payload of the held mission on to `to`.
pub(super) fn redirects(run: &mut Run, to: &str) -> Result<Uuid, HoldError> {
    let mission = run.mission();
    let says = run.says.clone();
    let inputs = [run.input()];
    run.says = says;
    run.core.redirect_held(mission, to, Some("kim"), &inputs)
}

/// The pick's end and the reading come in one report: no drive to the destination goes
/// out, and the robot waits at a wait node with the payload.
#[test]
fn a_wrong_payload_is_not_taken_to_the_destination() {
    let mut run = run();
    let decision = picks_and_reads(&mut run, WRONG);
    assert!(!sets_out_for_the_destination(&run, &decision));
    assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    let told = last(&run);
    assert_eq!(told.state, HostOrderState::Processing, "silent about holds");
    run.stands_held_at_the_wait_node();

    let params = standing(&run, PAYLOAD_ID_MISMATCH_CODE).expect("an alarm");
    assert_eq!(params["expected"], "C-1");
    assert_eq!(params["read"], "C-2");
    assert_eq!(params["robot"], run.robot.to_string());
    assert_eq!(params["order"], ORDER);
    let rows = run.core.held_missions();
    assert_eq!(rows[0].waits_for.as_deref(), Some("destination"));
    let said = rows[0].payload_identity.as_ref().expect("on the row");
    assert_eq!(said.expected.as_deref(), Some("C-1"));
    assert_eq!(said.scanned.as_deref(), Some("C-2"));
    assert_eq!(said.state.as_deref(), Some("mismatch"));
    assert!(!rows[0].can_resume);
    assert!(rows[0].can_redirect);
}

#[test]
fn a_reading_after_the_drive_set_out_stops_it() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.does_it();
    run.tick();
    let drive = run.on.as_ref().expect("driving on").0;
    run.reads = Some(reading(pick, WRONG));
    let decision = run.tick();
    let stopped = decision
        .interrupts
        .iter()
        .any(|i| matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == drive));
    assert!(stopped, "{:?}", decision.interrupts);
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    run.stands_held_at_the_wait_node();
}

/// The same reading in every frame after it changes nothing more.
#[test]
fn a_repeated_reading_acts_once() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    run.stands_held_at_the_wait_node();
    let since = hold(&run).since_ms;
    run.hears();
    for _ in 0..3 {
        run.tick();
    }
    assert!(run.hears().is_empty());
    assert_eq!(hold(&run).since_ms, since);
}

fn ends_as_a_mismatch(run: &mut Run, at: &str) {
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
    let place = match end.payload_location {
        Some(HostPayloadLocation::Destination { target }) => target,
        Some(HostPayloadLocation::Named { place }) => Some(place),
        other => panic!("{other:?}"),
    };
    assert_eq!(place.as_deref(), Some(at));
    assert_eq!(
        end.payload_identity,
        identity(NAMED, WRONG, HostIdentityState::Mismatch)
    );
    run.tick();
    assert_eq!(standing(run, PAYLOAD_ID_MISMATCH_CODE), None);
    assert!(run.core.held().is_empty());
    assert_eq!(run.core.orders()[0].order().state(), OrderState::Failed);
}

#[test]
fn the_upstream_sends_a_wrong_payload_on_and_the_order_fails() {
    for to in ["P-NEW", "P-DST"] {
        let mut run = run();
        picks_and_reads(&mut run, WRONG);
        run.stands_held_at_the_wait_node();
        sends_to(&mut run, to);
        assert!(run.core.held().is_empty(), "{to}: it goes on");
        ends_as_a_mismatch(&mut run, to);
    }
}

#[test]
fn a_person_sends_a_wrong_payload_on_and_the_order_fails() {
    for to in ["P-NEW", "P-DST"] {
        let mut run = run();
        picks_and_reads(&mut run, WRONG);
        run.stands_held_at_the_wait_node();
        let sent = redirects(&mut run, to);
        sent.expect("sent on");
        ends_as_a_mismatch(&mut run, to);
    }
}

/// Put down where a person or the upstream sent it, the payload is known to be there by what
/// says so of any drop, whoever sent it.
#[test]
fn a_payload_sent_on_is_known_by_its_drop_whoever_sent_it() {
    use probe_host_interface::HostPayloadEvidence::{Progress, RobotSensor};
    for by_person in [true, false] {
        for (load, evidence) in [(Some(false), RobotSensor), (None, Progress)] {
            let mut run = run();
            picks_and_reads(&mut run, WRONG);
            run.stands_held_at_the_wait_node();
            if by_person {
                redirects(&mut run, "P-NEW").expect("sent on");
            } else {
                sends_to(&mut run, "P-NEW");
            }
            run.until("drop", 1);
            run.does_it();
            let input = RobotInput {
                reported_load: load,
                ..run.input()
            };
            tick(&mut run.core, &[input]);
            let end = last(&run);
            assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
            let grounds = end.payload_grounds.expect("told");
            assert_eq!(grounds.evidence, Some(evidence), "by a person: {by_person}");
        }
    }
}

#[test]
fn a_plain_resume_of_a_wrong_payload_is_refused_and_a_settlement_fails_it() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    assert_eq!(
        run.core.resume_held(mission),
        Err(HoldError::PayloadMismatched)
    );
    let settled = run.core.settle_held(mission, &Settlement::Delivered);
    settled.expect("settled");
    let end = last(&run);
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
}

#[test]
fn a_site_that_carries_on_completes_the_order_and_says_it_was_wrong() {
    let mut run = run_of(OnMismatch::CarryOn, true, NAMED);
    picks_and_reads(&mut run, WRONG);
    run.tick();
    assert!(standing(&run, PAYLOAD_ID_MISMATCH_CODE).is_some());
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(
        end.payload_identity,
        identity(NAMED, WRONG, HostIdentityState::Mismatch)
    );
    run.tick();
    assert_eq!(standing(&run, PAYLOAD_ID_MISMATCH_CODE), None);
}

#[test]
fn the_named_payload_and_one_nothing_is_compared_with_go_as_before() {
    for (named, read) in [(NAMED, NAMED), (None, WRONG)] {
        let mut run = run_of(OnMismatch::Wait, true, named);
        picks_and_reads(&mut run, read);
        assert!(run.core.held().is_empty());
        assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    }
}

/// A reader frames and pads what it sends, and another vendor's robot passes that on: what
/// is left without it is the identifier, and what no order could name is no reading.
#[test]
fn what_a_robot_says_it_read_is_taken_as_an_order_names_it() {
    for framed in ["C-1\r\n", "C-1\0", "\u{2} C-1  "] {
        let mut run = run();
        picks_and_reads(&mut run, Some(framed));
        assert!(run.core.held().is_empty(), "{framed:?}");
        let kept = &run.core.missions()[0].scans()[0].report;
        assert_eq!(kept.id.as_deref(), NAMED, "{framed:?}");
    }
    for none in ["  ", "\0", "C\t1", &"7".repeat(101)] {
        let mut run = run();
        picks_and_reads(&mut run, Some(none));
        assert_eq!(hold(&run).cause, EndReason::PayloadUnread, "{none:?}");
        assert_eq!(run.core.missions()[0].scans()[0].report.id, None);
    }
    for (said, kept) in [("A1\0", Some("A1")), ("A\u{0}1", None)] {
        let mut run = run();
        run.until("pick", 1);
        let pick = run.on.as_ref().expect("on the pick").0;
        run.reads = Some(ScanReport {
            slot: Some(said.to_owned()),
            ..reading(pick, NAMED)
        });
        run.does_it();
        run.tick();
        let report = &run.core.missions()[0].scans()[0].report;
        assert_eq!(report.slot.as_deref(), kept, "{said:?}");
    }
}

#[test]
fn a_reading_that_comes_after_the_drop_is_only_recorded() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.until("drop", 1);
    run.does_it();
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    assert!(run.core.held().is_empty());
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    assert_eq!(standing(&run, PAYLOAD_ID_MISMATCH_CODE), None);
}

#[test]
fn with_no_wait_node_it_is_held_where_it_stands() {
    let mut run = run_of(OnMismatch::Wait, false, NAMED);
    let decision = picks_and_reads(&mut run, WRONG);
    assert!(!sets_out_for_the_destination(&run, &decision));
    for _ in 0..4 {
        run.tick();
    }
    assert!(run.on.is_none(), "nothing is sent");
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
}

pub(super) fn unread(payload_id: Option<&str>) -> Run {
    let mut run = run_of(OnMismatch::Wait, true, payload_id);
    let decision = picks_and_reads(&mut run, None);
    assert!(!sets_out_for_the_destination(&run, &decision));
    assert_eq!(hold(&run).cause, EndReason::PayloadUnread);
    assert!(hold(&run).unread);
    run.stands_held_at_the_wait_node();
    run.tick();
    assert!(standing(&run, PAYLOAD_ID_UNREAD_CODE).is_some());
    run
}

#[test]
fn an_unread_payload_waits_for_a_person_and_goes_on_by_the_named_id() {
    for named in [NAMED, None] {
        let mut run = unread(named);
        let mission = run.mission();
        let rows = run.core.held_missions();
        assert_eq!(rows[0].waits_for.as_deref(), Some("payload_id"));
        assert_eq!(rows[0].cause, "payload_unread");
        assert!(!rows[0].can_resume);
        assert_eq!(run.core.resume_held(mission), Err(HoldError::PayloadUnread));

        let entered = run.core.confirm_payload_id(mission, "C-1", Some("kim"));
        let entered = entered.expect("taken");
        assert!(entered.went_on && !entered.repeated);
        let again = run.core.confirm_payload_id(mission, "C-1", Some("kim"));
        let again = again.expect("the same again");
        assert!(again.repeated && !again.went_on);
        assert_eq!(
            run.core.confirm_payload_id(mission, "C-9", None),
            Err(HoldError::NotHeld)
        );
        let said = run.core.missions()[0].confirmed().expect("kept");
        assert_eq!(said.payload_id, "C-1");
        assert_eq!(said.by.as_deref(), Some("kim"));

        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed);
        assert_eq!(
            end.payload_identity,
            identity(named, NAMED, HostIdentityState::PersonConfirmed)
        );
        run.tick();
        assert_eq!(standing(&run, PAYLOAD_ID_UNREAD_CODE), None);
    }
}

#[test]
fn an_unread_payload_a_person_finds_wrong_is_a_mismatch() {
    let mut run = unread(NAMED);
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
    assert!(!entered.expect("taken").went_on);
    assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    assert!(!hold(&run).unread);
    run.tick();
    assert!(standing(&run, PAYLOAD_ID_MISMATCH_CODE).is_some());
    assert_eq!(standing(&run, PAYLOAD_ID_UNREAD_CODE), None);
    assert_eq!(
        run.core.resume_held(mission),
        Err(HoldError::PayloadMismatched)
    );
    sends_to(&mut run, "P-NEW");
    ends_as_a_mismatch(&mut run, "P-NEW");
}

#[test]
fn the_upstream_does_not_send_an_unread_payload_on() {
    let mut run = unread(NAMED);
    assert_eq!(sends_to(&mut run, "P-NEW"), None);
    assert!(hold(&run).unread);
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    entered.expect("taken");
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    let target = Some("P-NEW".to_owned());
    assert_eq!(
        end.payload_location,
        Some(HostPayloadLocation::Destination { target })
    );
}

#[test]
fn an_id_is_taken_only_by_a_hold_that_awaits_one() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    let mission = run.mission();
    assert_eq!(
        run.core.confirm_payload_id(mission, "C-1", None),
        Err(HoldError::NoIdAwaited)
    );
    assert_eq!(
        run.core.confirm_payload_id(Uuid::new_v4(), "C-1", None),
        Err(HoldError::NotHeld)
    );
}

/// What another fleet takes back from the ledger of this one.
pub(super) fn restarted(run: &mut Run) {
    let snapshot = through_the_ledger(&run.core, &[]);
    let mut core = core_with(OnMismatch::Wait, true);
    core.set_host(Box::new(run.host.clone()));
    core.restore(snapshot);
    run.core = core;
}

#[test]
fn a_restart_keeps_what_was_read_before_and_after_the_hold() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    assert!(run.core.held().is_empty(), "the pick is left to end");
    restarted(&mut run);
    run.does_it();
    let decision = run.tick();
    assert!(!sets_out_for_the_destination(&run, &decision));
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);

    restarted(&mut run);
    run.tick();
    run.tick();
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    assert!(standing(&run, PAYLOAD_ID_MISMATCH_CODE).is_some());
}

#[test]
fn a_restart_keeps_what_a_person_said_over_the_repeated_reading() {
    let mut run = unread(NAMED);
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    entered.expect("taken");
    restarted(&mut run);
    for _ in 0..3 {
        run.tick();
    }
    assert!(run.core.held().is_empty());
    let order = run.core.orders()[0].order().id().as_uuid();
    assert_eq!(
        run.core.payload_identity(order),
        identity(NAMED, NAMED, HostIdentityState::PersonConfirmed)
    );
}

/// Held already for a failed drive, the work keeps the cause and does not go on to the
/// destination by itself or by a plain resume.
#[test]
fn a_reading_marks_a_hold_made_for_something_else() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.does_it();
    run.tick();
    let drive = run.on.take().expect("driving on").0;
    run.fails(drive, "blocked", None);
    run.tick();
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    run.reads = Some(reading(pick, WRONG));
    for _ in 0..4 {
        run.tick();
    }
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    let mission = run.mission();
    assert_eq!(
        run.core.resume_held(mission),
        Err(HoldError::PayloadMismatched)
    );
}

/// A cancel by a person while the pick is still to end holds the work as cancelled: one
/// ending, the cancel's.
#[test]
fn a_cancel_before_the_hold_ends_the_order_as_cancelled() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    assert!(matches!(hold(&run).outcome, HeldOutcome::Cancelled { .. }));
    let settled = run.core.settle_held(mission, &Settlement::Unknown);
    settled.expect("settled");
    assert_eq!(last(&run).state, HostOrderState::Cancelled);
}

#[test]
fn a_refused_withdrawal_leaves_one_mismatch_hold() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    run.stands_held_at_the_wait_node();
    run.withdraw("m-1");
    run.tick();
    assert_eq!(run.core.held().len(), 1);
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    let mission = run.mission();
    let settled = run.core.settle_held(mission, &Settlement::Unknown);
    settled.expect("settled");
    let end = last(&run);
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
}

/// Sent elsewhere by a person, a payload nobody identified is no delivery there, and one
/// sent to the order's own destination is.
#[test]
fn a_person_sends_an_unread_payload_on() {
    for (to, state) in [
        ("P-NEW", HostOrderState::Failed),
        ("P-DST", HostOrderState::Completed),
    ] {
        let mut run = unread(NAMED);
        let sent = redirects(&mut run, to);
        sent.expect("sent on");
        let end = run.runs_to_its_end();
        assert_eq!(end.state, state, "{to}");
        let settled =
            (state == HostOrderState::Completed).then_some(HostEndReason::SettledByPerson);
        assert_eq!(end.end_reason, settled);
        run.tick();
        assert_eq!(standing(&run, PAYLOAD_ID_UNREAD_CODE), None);
    }
}

/// Stopped on the way a person sent it, the work turns back to the order's own
/// destination and is still not to be resumed there.
#[test]
fn a_wrong_payload_stopped_on_a_persons_way_is_held_as_wrong_still() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    let sent = redirects(&mut run, "P-NEW");
    sent.expect("sent on");
    run.tick();
    let drive = run.on.take().expect("driving there").0;
    run.fails(drive, "blocked", None);
    run.tick();
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
    assert_eq!(
        run.core.resume_held(mission),
        Err(HoldError::PayloadMismatched)
    );
    let drop = run.core.missions()[0].dag().tasks().iter();
    let drop = drop.filter(|t| t.task_type() == "drop").map(|t| t.target());
    assert_eq!(drop.collect::<Vec<_>>(), [Some("P-DST")]);
    let sent = redirects(&mut run, "P-NEW");
    sent.expect("sent on again");
    ends_as_a_mismatch(&mut run, "P-NEW");
}
