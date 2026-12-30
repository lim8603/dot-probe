//! What was read of a payload meets what else is said of its work: a withdrawal, a new
//! destination, a limit that passes, a failure, a person's word, a restart. Whichever
//! comes first, the payload goes nowhere on a word given before it was known, and its
//! order ends once, for one reason and with the payload where it is.

use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::{HANDSHAKE, ScanReport, ScanSource, TAKEN_OVER};
use probe_host_interface::HostStepKind::{self, Drop, Pick};
use probe_host_interface::{
    HostEndReason, HostIdentityState, HostOrder, HostOrderState, HostOrderStep,
    HostPayloadLocation, OrderStatusReport,
};
use probe_world::{ProtocolExecutor, RouteGraph};

use super::super::refused_cancels::tests::{ORDER, Run, core_of, floor, port};
use super::super::tests::{
    equipment_port, handshake_report, node, pinned, through_the_ledger, tick,
};
use super::super::{
    EndReason, ExceptionReport, FleetCore, HeldOutcome, HoldError, LadenCancel, PayloadPlace,
    RobotFaultState, Settlement, SitePolicy, Uuid,
};
use super::stop_tests::{
    NAMED, WRONG, declare, hold, identity, picks_and_reads, reading, redirects, run, run_of,
    sends_to, sets_out_for_the_destination, standing, unread,
};
use super::{PAYLOAD_ID_MISMATCH_CODE, PAYLOAD_ID_UNREAD_CODE};
use crate::payload_fit::PayloadFacts;
use crate::payload_hold::PayloadFound;
use crate::site_policy::{EvidenceGrade, OnMismatch};

const BARCODE: Option<ScanSource> = Some(ScanSource::Barcode);
const PICK_AND_DROP: [(HostStepKind, &str); 2] = [(Pick, "P-SRC"), (Drop, "P-DST")];

fn policy(on_mismatch: OnMismatch, on_cancel: LadenCancel) -> SitePolicy {
    SitePolicy {
        on_cancel,
        on_mismatch,
        ..SitePolicy::default()
    }
}

/// The floor, with X joined to nothing. `P-RF` at A asks for a radio the robot has not, and
/// `P-FAR` stands at X.
pub(super) fn core() -> FleetCore {
    let base = floor(true);
    let mut nodes: Vec<_> = base.nodes().cloned().collect();
    nodes.push(node("X", 40.0, 40.0));
    let graph = RouteGraph::from_nodes_and_links(nodes, base.links());
    let mut radio = equipment_port(ProtocolExecutor::Robot);
    "P-RF".clone_into(&mut radio.id);
    "A".clone_into(&mut radio.node_id);
    if let Some(runs) = &mut radio.direct_comm {
        "radio".clone_into(&mut runs.protocol_id);
    }
    let ports = [
        port("P-SRC", "M"),
        port("P-DST", "B"),
        port("P-NEW", "A"),
        port("P-FAR", "X"),
        radio,
    ];
    let mut core = core_of(LadenCancel::RefuseContinue, true);
    core.set_planner(Box::new(probe_router_astar::AstarRouter::new(
        graph.clone(),
    )));
    core.set_world_with_ports(graph, Vec::new(), &ports);
    let world = core.world.take().expect("a world");
    core.world = Some(world.with_protocols(vec![pinned("radio")]));
    declare(&mut core, BARCODE, None);
    core
}

fn running(steps: &[(HostStepKind, &str)]) -> Run {
    Run::naming(core(), steps, NAMED)
}

fn refusing_to_wait() -> Run {
    let mut run = running(&PICK_AND_DROP);
    run.core
        .set_site_policy(policy(OnMismatch::Wait, LadenCancel::RefuseWait));
    run
}

fn end(run: &Run) -> OrderStatusReport {
    run.host.status_of(ORDER).expect("a report")
}

fn place_of(report: &OrderStatusReport) -> Option<String> {
    match &report.payload_location {
        Some(HostPayloadLocation::Destination { target }) => target.clone(),
        Some(HostPayloadLocation::Named { place }) => Some(place.clone()),
        other => panic!("{other:?}"),
    }
}

pub(super) fn ends_wrong_at(run: &mut Run, at: &str) {
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
    assert_eq!(place_of(&end).as_deref(), Some(at));
    assert!(run.core.held().is_empty());
}

pub(super) fn on_the_pick(run: &mut Run) -> Uuid {
    run.until("pick", 1);
    run.on.as_ref().expect("on the pick").0
}

pub(super) fn read_on_try(pick: Uuid, attempt: u32, id: Option<&str>) -> ScanReport {
    ScanReport {
        attempt,
        ..reading(pick, id)
    }
}

/// The pick or drop the robot is on fails with the payload where `payload` says.
pub(super) fn fails_at(run: &mut Run, phase: TransferPhase, payload: PayloadHolder) {
    let (step, _) = run.on.take().expect("on a pick or drop");
    run.fails(step, HANDSHAKE, Some(handshake_report(phase, payload)));
    run.tick();
}

// ── An order that ends with its payload aboard ──────────────────────────

/// An order that only picks, and another of the same robot's that puts its payload down.
fn picks_for_another_order() -> Run {
    let run = running(&[(Pick, "P-SRC")]);
    let mut drop = HostOrder::new("MES-DROP", "P-SRC", "P-DST", "pallet")
        .with_steps(vec![HostOrderStep::new(Drop, "P-DST")]);
    drop.robot = Some("R-1".to_owned());
    run.host.submit(drop);
    run
}

fn drop_order_waits(run: &Run) -> bool {
    let missions = run.core.missions();
    missions.len() == 2 && !FleetCore::under_way(&missions[1])
}

#[test]
fn a_wrong_payload_is_not_left_to_the_order_that_puts_it_down() {
    let mut run = picks_for_another_order();
    picks_and_reads(&mut run, WRONG);
    assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
    run.stands_held_at_the_wait_node();
    assert!(drop_order_waits(&run));
    assert!(standing(&run, PAYLOAD_ID_MISMATCH_CODE).is_some());
    assert!(run.core.held_missions()[0].can_redirect);
    assert_eq!(redirects(&mut run, "P-NEW"), Ok(run.robot));
    run.until("drop", 1);
    assert!(drop_order_waits(&run));
    run.does_it();
    run.tick();
    let end = end(&run);
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
    assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
}

#[test]
fn a_person_settles_a_wrong_payload_of_an_order_that_only_picks() {
    let mut run = picks_for_another_order();
    picks_and_reads(&mut run, WRONG);
    let place = "the shelf".to_owned();
    let mission = run.mission();
    let settled = run
        .core
        .settle_held(mission, &Settlement::Elsewhere { place });
    settled.expect("held");
    let end = end(&run);
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
    assert_eq!(place_of(&end).as_deref(), Some("the shelf"));
}

/// Once a person has said that the unread payload is the order's, the order that picks is
/// done and the other puts the payload down.
#[test]
fn an_unread_payload_goes_on_to_the_order_that_puts_it_down_once_it_is_known() {
    for stopped_on_a_persons_way in [false, true] {
        let mut run = picks_for_another_order();
        picks_and_reads(&mut run, None);
        assert_eq!(hold(&run).cause, EndReason::PayloadUnread);
        run.stands_held_at_the_wait_node();
        assert!(drop_order_waits(&run));
        let mission = run.mission();
        if stopped_on_a_persons_way {
            redirects(&mut run, "P-NEW").expect("sent on");
            run.tick();
            let drive = run.on.take().expect("on its way").0;
            run.fails(drive, "blocked", None);
            run.tick();
            assert!(hold(&run).unread);
        }
        run.core
            .confirm_payload_id(mission, "C-1", None)
            .expect("taken");
        if stopped_on_a_persons_way {
            // It was stopped by the failure as well, which a person clears.
            run.core.resume_held(mission).expect("goes on");
        }
        run.tick();
        let end = end(&run);
        assert_eq!(end.state, HostOrderState::Completed);
        let robot_id = run.robot;
        assert_eq!(
            end.payload_location,
            Some(HostPayloadLocation::OnRobot { robot_id })
        );
        for _ in 0..12 {
            run.tick();
            if run.on.is_some() {
                run.does_it();
            }
        }
        let dropped = run.host.status_of("MES-DROP").expect("a report");
        assert_eq!(dropped.state, HostOrderState::Completed);
        assert_eq!(place_of(&dropped).as_deref(), Some("P-DST"));
    }
}

/// The drop a person had made elsewhere is let go once the payload is known to be the order's,
/// and only that one: an order that ends with a pick may have drops of its own before it.
#[test]
fn a_drop_a_person_added_is_let_go_after_the_orders_own() {
    let (on, off) = ((Pick, "P-SRC"), (Drop, "P-DST"));
    for steps in [vec![on], vec![on, off, on]] {
        let mut run = running(&steps);
        for _ in 1..steps.len().div_ceil(2) {
            picks_and_reads(&mut run, NAMED);
        }
        picks_and_reads(&mut run, None);
        run.stands_held_at_the_wait_node();
        redirects(&mut run, "P-NEW").expect("sent on");
        run.tick();
        let drive = run.on.take().expect("on its way").0;
        run.fails(drive, "blocked", None);
        run.tick();
        let mission = run.mission();
        run.core
            .confirm_payload_id(mission, "C-1", None)
            .expect("taken");
        run.core.resume_held(mission).expect("goes on");
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed, "{steps:?}");
        let robot_id = run.robot;
        let aboard = Some(HostPayloadLocation::OnRobot { robot_id });
        assert_eq!(end.payload_location, aboard, "{steps:?}");
    }
}

/// An order that only picks has nowhere to take its payload: a refused withdrawal leaves it
/// to end as it would, once the payload is known.
#[test]
fn a_refused_withdrawal_does_not_keep_an_order_that_only_picks() {
    let mut run = running(&[(Pick, "P-SRC")]);
    run.core
        .set_site_policy(policy(OnMismatch::Wait, LadenCancel::RefuseWait));
    picks_and_reads(&mut run, None);
    run.withdraw("m-1");
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    assert!(entered.expect("taken").went_on);
    run.tick();
    assert_eq!(end(&run).state, HostOrderState::Completed);
}

// ── Where a payload a person sent on is ─────────────────────────────────

fn sent_on_and_putting_it_down() -> Run {
    let mut run = running(&PICK_AND_DROP);
    picks_and_reads(&mut run, WRONG);
    run.stands_held_at_the_wait_node();
    redirects(&mut run, "P-NEW").expect("sent on");
    run.until("drop", 1);
    run
}

#[test]
fn a_drop_that_fails_where_a_person_sent_it_leaves_the_payload_there() {
    let mut run = sent_on_and_putting_it_down();
    fails_at(&mut run, TransferPhase::After, PayloadHolder::Equipment);
    let end = end(&run);
    assert_eq!(end.state, HostOrderState::Failed);
    assert_eq!(end.end_reason, Some(HostEndReason::PayloadMismatch));
    assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
}

#[test]
fn a_drop_stopped_where_a_person_sent_it_ends_there() {
    let mut run = sent_on_and_putting_it_down();
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    assert_eq!(hold(&run).place, PayloadPlace::Unknown);
    ends_wrong_at(&mut run, "P-NEW");
}

/// A person who says that payload was delivered says so of the order's destination, not of
/// the place the drop was stopped at.
#[test]
fn a_payload_of_a_stopped_drop_is_settled_by_the_orders_own_places() {
    let mut run = sent_on_and_putting_it_down();
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    let settled = run.core.settle_held(mission, &Settlement::Delivered);
    let target = Some("P-DST".to_owned());
    assert_eq!(settled, Ok(PayloadPlace::Destination { target }));
    assert_eq!(end(&run).end_reason, Some(HostEndReason::PayloadMismatch));
}

/// The robot let the drop go and reads the payload aboard: it may be sent on again, and the
/// work left goes to the order's own destination.
#[test]
fn a_stopped_drop_found_aboard_may_be_sent_on_again() {
    let mut run = sent_on_and_putting_it_down();
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    let (drop, _) = run.on.take().expect("the drop");
    run.fails(drop, probe_fleet_interface::CANCELLED, None);
    let mut loaded = run.input();
    loaded.reported_load = Some(true);
    run.core.begin_tick(&[loaded]);
    run.core.finish_tick();
    assert!(run.core.held_missions()[0].can_redirect);
    let tasks = run.core.missions()[0].dag().tasks().iter();
    let left = tasks.filter(|t| t.state() != super::TaskState::Completed);
    let left: Vec<_> = left.map(|t| (t.task_type(), t.target())).collect();
    assert_eq!(left, [("navigate", Some("B")), ("drop", Some("P-DST"))]);
    redirects(&mut run, "P-NEW").expect("sent on");
    ends_wrong_at(&mut run, "P-NEW");
}

/// Put down at neither place, the payload is aboard: the work goes to the order's own
/// destination again, by a drive there.
#[test]
fn a_drop_that_leaves_the_payload_aboard_turns_back_by_a_drive() {
    let mut run = running(&PICK_AND_DROP);
    picks_and_reads(&mut run, None);
    run.stands_held_at_the_wait_node();
    redirects(&mut run, "P-NEW").expect("sent on");
    run.until("drop", 1);
    fails_at(&mut run, TransferPhase::Before, PayloadHolder::Robot);
    assert!(hold(&run).unread);
    let mission = run.mission();
    run.core
        .confirm_payload_id(mission, "C-1", None)
        .expect("taken");
    run.core.resume_held(mission).expect("goes on");
    let sent = run.tick();
    assert_eq!(sent.dispatches[0].spec.task_type, "navigate");
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(place_of(&end).as_deref(), Some("P-DST"));
    assert_eq!(run.at, (20.0, 0.0));
}

/// Sent to a wait node after a drop failed, the robot drives back before it drops.
#[test]
fn a_robot_sent_to_wait_after_a_failed_drop_drives_back_to_it() {
    let mut run = refusing_to_wait();
    picks_and_reads(&mut run, None);
    run.withdraw("m-1");
    run.stands_held_at_the_wait_node();
    redirects(&mut run, "P-DST").expect("sent on");
    run.until("drop", 1);
    fails_at(&mut run, TransferPhase::Before, PayloadHolder::Robot);
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    run.core
        .confirm_payload_id(mission, "C-1", None)
        .expect("taken");
    run.core.resume_held(mission).expect("a person says so");
    let sent = run.tick();
    assert_eq!(sent.dispatches[0].spec.task_type, "navigate");
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    assert_eq!(run.at, (20.0, 0.0));
}

/// The place that counts is the last drop's, whatever was put down before it.
#[test]
fn a_second_payload_taken_to_its_destination_is_delivered() {
    let steps = [
        (Pick, "P-SRC"),
        (Drop, "P-NEW"),
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
    ];
    let mut run = running(&steps);
    let first = on_the_pick(&mut run);
    run.reads = Some(reading(first, NAMED));
    run.tick();
    run.does_it();
    run.until("pick", 1);
    let second = run.on.as_ref().expect("on the second pick").0;
    assert_ne!(first, second);
    run.reads = Some(reading(second, None));
    run.does_it();
    run.tick();
    assert!(hold(&run).unread);
    redirects(&mut run, "P-DST").expect("sent on");
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(place_of(&end).as_deref(), Some("P-DST"));
}

/// What was read of a payload put down says nothing of the next one.
#[test]
fn a_reading_of_the_payload_before_does_not_stop_the_next_pick() {
    let steps = [
        (Pick, "P-SRC"),
        (Drop, "P-NEW"),
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
    ];
    let mut run = running(&steps);
    let first = on_the_pick(&mut run);
    run.until("drop", 1);
    run.does_it();
    run.reads = Some(reading(first, WRONG));
    run.tick();
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

// ── A new destination and the reading ───────────────────────────────────

/// The upstream was told of the wrong payload as it was read, and says where it goes before
/// the pick is through: the robot goes there without stopping.
#[test]
fn a_destination_given_since_the_reading_is_the_answer_to_it() {
    for to in ["P-NEW", "P-DST"] {
        for restarts in [false, true] {
            let mut run = running(&PICK_AND_DROP);
            let pick = on_the_pick(&mut run);
            run.reads = Some(reading(pick, WRONG));
            run.tick();
            sends_to(&mut run, to);
            if restarts {
                restarted(&mut run, policy(OnMismatch::Wait, LadenCancel::default()));
            }
            run.does_it();
            run.tick();
            assert!(run.core.held().is_empty(), "{to}: it goes on");
            assert!(standing(&run, PAYLOAD_ID_MISMATCH_CODE).is_some());
            ends_wrong_at(&mut run, to);
        }
    }
}

/// So does one that drives already, off its way.
#[test]
fn a_destination_given_to_a_robot_yet_to_stop_is_the_answer_too() {
    let mut run = running(&PICK_AND_DROP);
    let pick = on_the_pick(&mut run);
    run.does_it();
    run.tick();
    run.tick();
    run.reads = Some(reading(pick, WRONG));
    let reads = run.input();
    run.core.take_scans(&[reads]);
    sends_to(&mut run, "P-NEW");
    run.tick();
    assert!(run.core.held().is_empty());
    ends_wrong_at(&mut run, "P-NEW");
}

#[test]
fn a_destination_given_before_the_reading_is_no_answer_to_it() {
    let mut run = running(&PICK_AND_DROP);
    let pick = on_the_pick(&mut run);
    sends_to(&mut run, "P-NEW");
    run.reads = Some(reading(pick, WRONG));
    run.does_it();
    run.tick();
    assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
    let mission = run.mission();
    assert_eq!(
        run.core.resume_held(mission),
        Err(HoldError::PayloadMismatched)
    );
    sends_to(&mut run, "P-NEW");
    ends_wrong_at(&mut run, "P-NEW");
}

/// Answered, and the pick then made over: what the upstream said was of the payload before.
#[test]
fn a_payload_picked_since_the_answer_is_judged_by_itself() {
    for (read, state) in [
        (NAMED, HostOrderState::Completed),
        (WRONG, HostOrderState::Failed),
    ] {
        let mut run = running(&PICK_AND_DROP);
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, WRONG));
        run.tick();
        sends_to(&mut run, "P-NEW");
        run.on = None;
        run.fails(pick, TAKEN_OVER, None);
        run.until("pick", 1);
        run.reads = Some(read_on_try(pick, 2, read));
        run.does_it();
        run.tick();
        assert_eq!(
            run.core.held().len(),
            usize::from(read == WRONG),
            "{read:?}"
        );
        if read == WRONG {
            sends_to(&mut run, "P-NEW");
        }
        let end = run.runs_to_its_end();
        assert_eq!(end.state, state);
        assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
    }
}

/// A new destination does not say which payload it is, and is kept: once a person has said,
/// the robot goes there by itself, whatever else it waited for the upstream for.
#[test]
fn a_known_payload_goes_on_by_itself_to_the_place_given_meanwhile() {
    #[derive(Debug, PartialEq)]
    enum Beside {
        Nothing,
        Withdrawal,
        Limit,
    }
    for beside in [Beside::Nothing, Beside::Withdrawal, Beside::Limit] {
        for before_the_hold in [false, true] {
            let mut run = refusing_to_wait();
            if beside == Beside::Limit {
                declare(&mut run.core, BARCODE, Some(3_600));
            }
            let pick = on_the_pick(&mut run);
            if beside == Beside::Withdrawal {
                run.withdraw("m-1");
            }
            run.reads = Some(reading(pick, None));
            if before_the_hold {
                run.tick();
                sends_to(&mut run, "P-NEW");
            }
            run.does_it();
            run.tick();
            assert!(hold(&run).unread, "{beside:?}");
            run.stands_held_at_the_wait_node();
            if beside == Beside::Limit {
                run.core.clock.advance(3_600_000).expect("the limit passes");
                run.tick();
            }
            if !before_the_hold {
                assert_eq!(sends_to(&mut run, "P-NEW"), None, "{beside:?}");
            }
            run.tick();
            assert!(run.on.is_none(), "it waits still");
            let mission = run.mission();
            assert_eq!(run.core.resume_held(mission), Err(HoldError::PayloadUnread));
            let entered = run.core.confirm_payload_id(mission, "C-1", None);
            assert!(entered.expect("taken").went_on, "{beside:?}");
            let end = run.runs_to_its_end();
            let state = if beside == Beside::Limit {
                HostOrderState::DeadlineExceeded
            } else {
                HostOrderState::Completed
            };
            assert_eq!(end.state, state, "{beside:?}, {before_the_hold}");
            assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
        }
    }
}

/// So where the robot waited for that place first, and what it could not read came after.
#[test]
fn a_payload_unread_since_the_withdrawal_goes_on_once_known_and_told_where() {
    let mut run = refusing_to_wait();
    let pick = on_the_pick(&mut run);
    run.withdraw("m-1");
    run.does_it();
    run.tick();
    assert_eq!(hold(&run).cause, EndReason::UpstreamCancel);
    run.reads = Some(reading(pick, None));
    run.tick();
    assert!(hold(&run).unread);
    assert_eq!(sends_to(&mut run, "P-NEW"), None);
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    assert!(entered.expect("taken").went_on);
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
}

// ── A withdrawal and the reading ────────────────────────────────────────

/// The payload known at last says nothing of where it is to go: the robot waits for that
/// still, whichever of the two came first, and over a restart.
#[test]
fn a_known_payload_waits_still_for_the_place_a_withdrawal_asks_for() {
    #[derive(Debug)]
    enum Withdrawn {
        BeforeTheReading,
        BeforeTheHold,
        Held,
    }
    for withdrawn in [
        Withdrawn::BeforeTheReading,
        Withdrawn::BeforeTheHold,
        Withdrawn::Held,
    ] {
        let mut run = refusing_to_wait();
        let pick = on_the_pick(&mut run);
        if matches!(withdrawn, Withdrawn::BeforeTheReading) {
            run.withdraw("m-1");
        }
        run.reads = Some(reading(pick, None));
        run.tick();
        if matches!(withdrawn, Withdrawn::BeforeTheHold) {
            run.withdraw("m-1");
        }
        run.does_it();
        run.tick();
        run.stands_held_at_the_wait_node();
        if matches!(withdrawn, Withdrawn::Held) {
            run.withdraw("m-1");
        }
        restarted(&mut run, policy(OnMismatch::Wait, LadenCancel::RefuseWait));
        run.tick();
        let rows = run.core.held_missions();
        assert_eq!(rows[0].cause, "upstream_cancel", "{withdrawn:?}");
        assert_eq!(rows[0].waits_for.as_deref(), Some("payload_id"));

        let mission = run.mission();
        let entered = run.core.confirm_payload_id(mission, "C-1", None);
        assert!(!entered.expect("taken").went_on, "{withdrawn:?}");
        for _ in 0..4 {
            run.tick();
        }
        assert_eq!(run.at, (10.0, 5.0), "{withdrawn:?}: it waits");
        let rows = run.core.held_missions();
        assert_eq!(rows[0].waits_for.as_deref(), Some("destination"));
        assert_eq!(sends_to(&mut run, "P-NEW"), Some(run.robot));
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed);
        assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
    }
}

/// A place given before the withdrawal is not the one it asks for.
#[test]
fn a_withdrawal_since_the_place_was_given_asks_for_another() {
    let mut run = refusing_to_wait();
    picks_and_reads(&mut run, None);
    sends_to(&mut run, "P-NEW");
    run.withdraw("m-1");
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    assert!(!entered.expect("taken").went_on);
    assert_eq!(run.core.held().len(), 1);
}

/// A person ends an order whose withdrawal was refused: withdrawn, unread or not.
#[test]
fn an_unread_payload_of_a_withdrawn_order_settles_as_withdrawn() {
    let mut run = refusing_to_wait();
    picks_and_reads(&mut run, None);
    run.withdraw("m-1");
    let mission = run.mission();
    let settled = run.core.settle_held(mission, &Settlement::Unknown);
    settled.expect("held");
    assert_eq!(end(&run).state, HostOrderState::Cancelled);
}

// ── Work that goes on to an ending decided before ───────────────────────

/// A pick that failed with the payload at neither side, its order past its limit since. A
/// person has it go on: it ends overdue wherever it ends.
fn overdue_and_picking_again() -> (Run, Uuid) {
    let mut run = running(&PICK_AND_DROP);
    declare(&mut run.core, BARCODE, Some(3_600));
    let pick = on_the_pick(&mut run);
    fails_at(&mut run, TransferPhase::During, PayloadHolder::Unknown);
    run.core.clock.advance(3_600_000).expect("the limit passes");
    run.tick();
    let mission = run.mission();
    run.core.resume_held(mission).expect("a person says so");
    run.until("pick", 1);
    (run, pick)
}

#[test]
fn a_wrong_payload_of_an_order_to_end_overdue_waits_and_ends_overdue() {
    let (mut run, pick) = overdue_and_picking_again();
    run.reads = Some(read_on_try(pick, 2, WRONG));
    run.does_it();
    run.tick();
    let mission = run.mission();
    assert_eq!(
        run.core.resume_held(mission),
        Err(HoldError::PayloadMismatched)
    );
    assert_eq!(hold(&run).outcome, HeldOutcome::DeadlineExceeded);
    let rows = run.core.held_missions();
    assert_eq!(rows[0].waits_for.as_deref(), Some("destination"));
    assert!(!rows[0].can_resume);
    run.stands_held_at_the_wait_node();
    sends_to(&mut run, "P-NEW");
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::DeadlineExceeded);
    assert_eq!(place_of(&end).as_deref(), Some("P-NEW"));
}

#[test]
fn an_unread_payload_of_an_order_to_end_overdue_takes_its_id() {
    for (entered, goes) in [("C-1", true), ("C-2", false)] {
        let (mut run, pick) = overdue_and_picking_again();
        run.reads = Some(read_on_try(pick, 2, None));
        run.does_it();
        run.tick();
        run.stands_held_at_the_wait_node();
        let mission = run.mission();
        assert_eq!(run.core.resume_held(mission), Err(HoldError::PayloadUnread));
        let entered = run.core.confirm_payload_id(mission, entered, None);
        assert_eq!(entered.expect("taken").went_on, goes);
        if !goes {
            assert_eq!(
                run.core.resume_held(mission),
                Err(HoldError::PayloadMismatched)
            );
            continue;
        }
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::DeadlineExceeded);
        assert_eq!(place_of(&end).as_deref(), Some("P-DST"));
    }
}

// ── A reason that is gone ───────────────────────────────────────────────

#[test]
fn a_payload_read_again_as_the_orders_own_does_not_stop() {
    let mut run = running(&PICK_AND_DROP);
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    run.on = None;
    run.fails(pick, TAKEN_OVER, None);
    run.until("pick", 1);
    run.reads = Some(read_on_try(pick, 2, NAMED));
    run.does_it();
    run.tick();
    assert!(run.core.held().is_empty(), "{:?}", run.core.held());
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

#[test]
fn a_site_that_has_wrong_payloads_carried_on_since_the_reading_stops_none() {
    let mut run = running(&PICK_AND_DROP);
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    let carries_on = policy(OnMismatch::CarryOn, LadenCancel::default());
    run.core.set_site_policy(carries_on);
    run.does_it();
    run.tick();
    assert!(run.core.held().is_empty(), "{:?}", run.core.held());
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

/// Held by then, it stays so: a changed word lets nothing go that waits for a person.
#[test]
fn a_hold_stands_whatever_the_site_says_since() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    let carries_on = policy(OnMismatch::CarryOn, LadenCancel::default());
    run.core.set_site_policy(carries_on);
    run.tick();
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
}

// ── What the upstream and a person hear ─────────────────────────────────

/// The upstream hears what a person found whatever the site has it hear of holds.
#[test]
fn the_upstream_hears_which_payload_a_person_found() {
    use HostIdentityState::{Mismatch, PersonConfirmed};
    for exception_report in [ExceptionReport::Silent, ExceptionReport::Notify] {
        for (found, state) in [("C-1", PersonConfirmed), ("C-2", Mismatch)] {
            let mut run = unread(NAMED);
            run.core.site.exception_report = exception_report;
            run.hears();
            let mission = run.mission();
            let entered = run.core.confirm_payload_id(mission, found, Some("kim"));
            entered.expect("taken");
            let told = run.hears();
            assert_eq!(told.len(), 1, "{exception_report:?}: {told:?}");
            assert_eq!(
                told[0].payload_identity,
                identity(NAMED, Some(found), state)
            );
        }
    }
}

/// Held for a failure as well, the payload's identifier is taken and kept, and what the work
/// stands for still is the hold's to say.
#[test]
fn an_id_is_kept_where_the_work_cannot_go_on_by_it() {
    let mut run = running(&PICK_AND_DROP);
    let pick = on_the_pick(&mut run);
    run.does_it();
    run.tick();
    let drive = run.on.take().expect("driving on").0;
    run.fails(drive, "blocked", None);
    run.tick();
    run.reads = Some(reading(pick, None));
    run.tick();
    let mission = run.mission();
    assert!(hold(&run).unread);
    let entered = run.core.confirm_payload_id(mission, "C-1", Some("kim"));
    assert!(!entered.expect("taken").went_on);
    assert!(run.core.missions()[0].confirmed().is_some());
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    let rows = run.core.held_missions();
    assert_eq!(
        (rows[0].waits_for.as_deref(), rows[0].can_resume),
        (None, true)
    );
    let again = run.core.confirm_payload_id(mission, "C-1", Some("kim"));
    assert!(again.expect("the same again").repeated);
    run.core.resume_held(mission).expect("goes on");
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

// ── What a person may send on ───────────────────────────────────────────

/// All that a refusal may not touch.
fn kept(run: &mut Run) -> String {
    let says = run.says.clone();
    let input = run.input();
    run.says = says;
    format!("{:?}", run.core.order_ledger_rows(&[input]))
}

/// The drop goes on to its end though it was told to stop: the payload may be put down by
/// then, and is not to be sent anywhere.
#[test]
fn a_payload_being_put_down_is_not_sent_on() {
    let mut run = sent_on_and_putting_it_down();
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    run.tick();
    assert!(!run.core.held_missions()[0].can_redirect);
    let before = kept(&mut run);
    let sent = redirects(&mut run, "P-DST");
    assert_eq!(sent, Err(HoldError::NotConfirmedAboard));
    assert_eq!(kept(&mut run), before);
    ends_wrong_at(&mut run, "P-NEW");
}

/// A person's place is judged as the upstream's is, and a refusal changes nothing.
#[test]
fn a_place_the_robot_cannot_serve_is_refused_and_nothing_changes() {
    for steps in [&PICK_AND_DROP[..], &PICK_AND_DROP[..1]] {
        for (to, refusal) in [
            ("P-RF", HoldError::CannotPutDownThere),
            ("P-FAR", HoldError::CannotPutDownThere),
            ("NOWHERE", HoldError::UnknownPlace),
        ] {
            let mut run = running(steps);
            picks_and_reads(&mut run, WRONG);
            run.stands_held_at_the_wait_node();
            let before = kept(&mut run);
            assert_eq!(redirects(&mut run, to), Err(refusal), "{to}");
            assert_eq!(kept(&mut run), before, "{to}");
        }
    }
}

// ── After a restart, before the handover ────────────────────────────────

/// What another fleet takes back from the ledger of this one.
pub(super) fn restarted(run: &mut Run, site: SitePolicy) {
    let says = run.says.clone();
    let input = run.input();
    run.says = says;
    let snapshot = through_the_ledger(&run.core, &[input]);
    let mut again = core();
    again.set_site_policy(site);
    again.set_host(Box::new(run.host.clone()));
    again.restore(snapshot);
    run.core = again;
}

/// Until the handover nobody knows what the site makes of a wrong payload: the reading is
/// kept, nothing more goes out, and an order that ends with the pick does not end.
#[test]
fn a_reading_before_the_handover_is_judged_by_the_word_it_brings() {
    for steps in [&PICK_AND_DROP[..], &PICK_AND_DROP[..1]] {
        for (on_mismatch, read, held) in [
            (OnMismatch::CarryOn, WRONG, false),
            (OnMismatch::Wait, WRONG, true),
            (OnMismatch::CarryOn, None, true),
            (OnMismatch::Wait, NAMED, false),
        ] {
            let mut run = running(steps);
            let pick = on_the_pick(&mut run);
            restarted(&mut run, SitePolicy::default());
            run.core.set_payload_facts(PayloadFacts::default());
            run.core.await_handover();
            run.reads = Some(reading(pick, read));
            run.does_it();
            for _ in 0..3 {
                let decision = run.tick();
                assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
            }
            assert!(run.core.held().is_empty(), "not judged yet");
            assert_eq!(
                run.core.missions()[0].scans().len(),
                1,
                "the reading is kept"
            );
            if read != NAMED {
                assert!(!end(&run).state.is_final());
            }

            declare(&mut run.core, BARCODE, None);
            run.core
                .set_site_policy(policy(on_mismatch, LadenCancel::default()));
            run.core.end_handover();
            run.tick();
            assert_eq!(run.core.held().len(), usize::from(held), "{read:?}");
            if !held {
                assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
            }
        }
    }
}

/// So is a hold made meanwhile for something else.
#[test]
fn a_hold_from_before_the_handover_takes_the_reading_up_after_it() {
    let mut run = running(&PICK_AND_DROP);
    let pick = on_the_pick(&mut run);
    run.does_it();
    run.tick();
    let drive = run.on.take().expect("driving on").0;
    restarted(&mut run, SitePolicy::default());
    run.core.await_handover();
    run.reads = Some(reading(pick, WRONG));
    run.fails(drive, "blocked", None);
    run.tick();
    assert_eq!(hold(&run).outcome, HeldOutcome::MissionFailed);
    run.core.end_handover();
    run.tick();
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    assert_eq!(hold(&run).outcome, HeldOutcome::PayloadMismatch);
}

// ── What does not stop the work, or move the robot ──────────────────────

/// Stopped by a failure, the robot moves for nobody but the person who has it go on, whatever
/// is read of its payload.
#[test]
fn a_robot_held_for_a_failure_does_not_go_to_wait_for_a_reading() {
    for read in [WRONG, None] {
        let mut run = running(&PICK_AND_DROP);
        let pick = on_the_pick(&mut run);
        run.does_it();
        run.tick();
        let drive = run.on.take().expect("driving on").0;
        run.fails(drive, "blocked", None);
        run.tick();
        run.reads = Some(reading(pick, read));
        for _ in 0..6 {
            assert!(run.tick().dispatches.is_empty(), "{read:?}");
        }
        assert!(hold(&run).of_identity());
        assert!(!run.goes_to_wait());
    }
}

/// A robot may say what it carries by numbers of its own. Of a type the fleet does not read
/// that is kept and told, and stops nothing.
#[test]
fn a_reading_nobody_asked_for_stops_nothing() {
    use HostIdentityState::{Mismatch, Unreadable};
    for steps in [&PICK_AND_DROP[..], &PICK_AND_DROP[..1]] {
        for (read, state) in [(WRONG, Mismatch), (None, Unreadable)] {
            let mut run = running(steps);
            declare(&mut run.core, None, None);
            picks_and_reads(&mut run, read);
            assert!(run.core.held().is_empty());
            for code in [PAYLOAD_ID_MISMATCH_CODE, PAYLOAD_ID_UNREAD_CODE] {
                assert_eq!(standing(&run, code), None);
            }
            let end = run.runs_to_its_end();
            assert_eq!(end.state, HostOrderState::Completed);
            assert_eq!(end.payload_identity, identity(NAMED, read, state));
        }
    }
}

// ── Which try a reading is of ───────────────────────────────────────────

/// A pick read on its first try, made over after it failed and done with no reading: the
/// payload may be another by then.
#[test]
fn a_reading_of_a_try_before_says_nothing_of_the_payload_aboard() {
    use HostIdentityState::{NotScanned, Unreadable};
    for (asked, state) in [(false, NotScanned), (true, Unreadable)] {
        let mut run = running(&PICK_AND_DROP);
        run.reads_labels = asked;
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, NAMED));
        run.tick();
        fails_at(&mut run, TransferPhase::During, PayloadHolder::Unknown);
        run.reads = None;
        let mission = run.mission();
        run.core.resume_held(mission).expect("a person says so");
        run.until("pick", 1);
        run.does_it();
        run.tick();
        let order = run.core.orders()[0].order().id().as_uuid();
        assert_eq!(
            run.core.payload_identity(order),
            identity(NAMED, None, state),
            "asked: {asked}"
        );
        assert_eq!(run.core.held().len(), usize::from(asked));
    }
}

/// Read, then failed, and found aboard by a person: the reading is of the very try that put
/// the payload there.
#[test]
fn a_reading_of_the_try_a_person_found_done_counts() {
    for (read, held) in [(NAMED, false), (WRONG, true)] {
        let mut run = running(&PICK_AND_DROP);
        run.reads_labels = true;
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, read));
        fails_at(&mut run, TransferPhase::After, PayloadHolder::Robot);
        let mission = run.mission();
        let resumed = run
            .core
            .resume_from(mission, Some(PayloadFound::OnRobot), &[]);
        assert_eq!(resumed.is_err(), held, "{resumed:?}");
        run.tick();
        assert_eq!(run.core.held().len(), usize::from(held));
        if !held {
            assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
        }
    }
}

/// Stopped as it read, the robot says nothing of a reading, and a person finds the payload
/// aboard: which it is nobody knows, though no reading failed.
#[test]
fn a_pick_done_without_the_reading_it_asked_for_waits_for_the_id() {
    for restarts in [false, true] {
        let mut run = running(&PICK_AND_DROP);
        run.reads_labels = true;
        on_the_pick(&mut run);
        fails_at(&mut run, TransferPhase::After, PayloadHolder::Robot);
        assert_eq!(hold(&run).cause, EndReason::TaskFailed);
        assert!(!hold(&run).unread, "the pick is not done");
        if restarts {
            restarted(&mut run, policy(OnMismatch::Wait, LadenCancel::default()));
            run.tick();
        }
        run.hears();
        let mission = run.mission();
        let resumed = run
            .core
            .resume_from(mission, Some(PayloadFound::OnRobot), &[]);
        resumed.expect("a person says so");
        let decision = run.tick();
        assert!(!sets_out_for_the_destination(&run, &decision));
        assert_eq!(hold(&run).cause, EndReason::PayloadUnread);
        let unreadable = identity(NAMED, None, HostIdentityState::Unreadable);
        assert_eq!(end(&run).payload_identity, unreadable);
        run.stands_held_at_the_wait_node();
        assert!(standing(&run, PAYLOAD_ID_UNREAD_CODE).is_some());
        let entered = run.core.confirm_payload_id(mission, "C-1", Some("kim"));
        assert!(entered.expect("taken").went_on);
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed);
        assert_eq!(
            end.payload_identity,
            identity(NAMED, NAMED, HostIdentityState::PersonConfirmed)
        );
    }
}

/// A robot of a site of `min_grade` cut off as it picked: a person says that the payload is
/// aboard, and the robot stands for its identifier. Returns the pick.
fn aboard_and_not_read(min_grade: EvidenceGrade) -> (Run, Uuid) {
    let mut run = running(&PICK_AND_DROP);
    run.core.set_site_policy(SitePolicy {
        min_grade,
        ..SitePolicy::default()
    });
    run.reads_labels = true;
    let pick = on_the_pick(&mut run);
    fails_at(&mut run, TransferPhase::After, PayloadHolder::Robot);
    let mission = run.mission();
    let found = Some(PayloadFound::OnRobot);
    let resumed = run.core.resume_from(mission, found, &[]);
    resumed.expect("a person says so");
    run.stands_held_at_the_wait_node();
    assert!(hold(&run).unread);
    (run, pick)
}

/// What the robot read comes once it is heard again. The order's own payload goes on where it
/// is still aboard, and otherwise once a person says so: nobody is asked for an identifier the
/// robot has told by then.
#[test]
fn a_reading_that_comes_while_its_id_is_awaited_is_taken_for_it() {
    for (min_grade, load, goes) in [
        (EvidenceGrade::L2, Some(true), true),
        (EvidenceGrade::L2, Some(false), false),
        (EvidenceGrade::L2, None, false),
        (EvidenceGrade::L3, None, true),
    ] {
        let (mut run, pick) = aboard_and_not_read(min_grade);
        run.reads = Some(reading(pick, NAMED));
        run.load = load;
        run.tick();
        let case = format!("{min_grade:?} {load:?}");
        assert_eq!(run.core.held().is_empty(), goes, "{case}");
        run.load = None;
        if !goes {
            let row = run.core.held_missions().remove(0);
            assert_eq!((row.waits_for, row.can_resume), (None, true), "{case}");
            run.tick();
            assert_eq!(run.core.held().len(), 1, "{case}: it waits for a person");
            let mission = run.mission();
            run.core.resume_held(mission).expect("a person says so");
        }
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed);
        let read = identity(NAMED, NAMED, HostIdentityState::Match);
        assert_eq!(end.payload_identity, read);
    }
}

/// Off automatic or at fault, the robot goes for nobody but a person, whatever it read.
#[test]
fn a_reading_that_comes_with_its_robot_at_fault_waits_for_a_person() {
    for manual in [true, false] {
        let (mut run, pick) = aboard_and_not_read(EvidenceGrade::L3);
        run.reads = Some(reading(pick, NAMED));
        let mut input = run.input();
        if manual {
            input.automatic = false;
        } else {
            input.reported_fault = RobotFaultState::EmergencyStop;
        }
        tick(&mut run.core, &[input]);
        run.tick();
        assert!(!hold(&run).unread, "manual: {manual}");
        assert!(run.core.held_missions()[0].can_resume);
    }
}

/// Another payload than the order's by that reading, it waits for where it goes.
#[test]
fn a_wrong_reading_that_comes_while_its_id_is_awaited_stops_the_payload() {
    let (mut run, pick) = aboard_and_not_read(EvidenceGrade::L2);
    run.core.site.exception_report = ExceptionReport::Notify;
    run.hears();
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    let told = run.hears().pop().expect("the upstream is told");
    assert_eq!(told.end_reason, Some(HostEndReason::PayloadMismatch));
    assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
    assert!(!hold(&run).unread);
    let row = run.core.held_missions().remove(0);
    assert_eq!(row.waits_for.as_deref(), Some("destination"));
    assert_eq!(sends_to(&mut run, "P-NEW"), Some(run.robot));
    ends_wrong_at(&mut run, "P-NEW");
}

/// Sent on by a person with nobody knowing which payload it was, and stopped on that way: the
/// reading that came since is what holds it, and no identifier is awaited.
#[test]
fn a_reading_that_comes_on_a_persons_way_answers_for_the_id() {
    for (read, can_resume) in [(NAMED, true), (WRONG, false)] {
        let (mut run, pick) = aboard_and_not_read(EvidenceGrade::L2);
        redirects(&mut run, "P-NEW").expect("sent on");
        run.tick();
        run.reads = Some(reading(pick, read));
        run.tick();
        let drive = run.on.take().expect("on its way").0;
        run.fails(drive, "blocked", None);
        run.tick();
        run.tick();
        assert_eq!(hold(&run).cause, EndReason::TaskFailed);
        assert!(!hold(&run).unread, "{read:?}");
        assert_eq!(hold(&run).is_wrong(), read == WRONG);
        assert_eq!(run.core.held_missions()[0].can_resume, can_resume);
    }
}

/// Entered before the handover, the identifier is kept: what the site makes of a wrong payload
/// comes with that, and the work is judged by it then.
#[test]
fn an_id_entered_before_the_handover_is_judged_after_it() {
    for (entered, goes) in [("C-1", true), ("C-2", false)] {
        let mut run = running(&PICK_AND_DROP);
        picks_and_reads(&mut run, None);
        run.stands_held_at_the_wait_node();
        restarted(&mut run, SitePolicy::default());
        run.core.await_handover();
        run.tick();
        let mission = run.mission();
        let said = run.core.confirm_payload_id(mission, entered, Some("kim"));
        assert!(!said.expect("taken").went_on, "{entered}: not judged yet");
        assert!(hold(&run).unread);
        run.load = Some(true);
        run.tick();
        assert_eq!(run.core.held().len(), 1, "{entered}");
        let again = run.core.confirm_payload_id(mission, entered, Some("kim"));
        assert!(again.expect("the same again").repeated);

        run.core.end_handover();
        run.tick();
        assert_eq!(run.core.held().is_empty(), goes, "{entered}");
        run.load = None;
        if goes {
            assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
        } else {
            assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
            assert!(!hold(&run).unread);
            sends_to(&mut run, "P-NEW");
            ends_wrong_at(&mut run, "P-NEW");
        }
    }
}

/// Asked for no reading, a pick done without one is as ever.
#[test]
fn a_pick_done_with_no_reading_asked_goes_on() {
    let mut run = run_of(OnMismatch::Wait, true, NAMED);
    run.until("navigate", 2);
    assert!(run.core.held().is_empty());
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(
        end.payload_identity,
        identity(NAMED, None, HostIdentityState::NotScanned)
    );
}

// ── A pick a person said was done, and was not ──────────────────────────

/// The pick asked for a reading and stopped, done by the word of a person who finds the
/// payload aboard. Which it is nobody knows, and the robot refuses to drive out and wait.
fn said_aboard_and_unread() -> Run {
    let mut run = running(&PICK_AND_DROP);
    run.reads_labels = true;
    on_the_pick(&mut run);
    fails_at(&mut run, TransferPhase::During, PayloadHolder::Unknown);
    let mission = run.mission();
    let resumed = run
        .core
        .resume_from(mission, Some(PayloadFound::OnRobot), &[]);
    resumed.expect("a person says so");
    for _ in 0..2 {
        refuses(&mut run);
    }
    assert_eq!(hold(&run).cause, EndReason::PayloadUnread);
    run
}

fn refuses(run: &mut Run) {
    let input = run.input();
    for sent in tick(&mut run.core, &[input]).dispatches {
        let reason = "equipment: the payload may hang";
        run.core.refuse_dispatch(sent.task_uuid, run.robot, reason);
    }
}

/// Work held because its robot keeps refusing it takes up what was read of its payload as any
/// hold does: the site has a wrong one stop from then on, and a person sends it elsewhere.
#[test]
fn a_wrong_payload_stops_work_held_for_a_refusal() {
    let mut run = running(&PICK_AND_DROP);
    run.core
        .set_site_policy(policy(OnMismatch::CarryOn, LadenCancel::default()));
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.does_it();
    for _ in 0..=70 {
        run.core.clock.advance(900).expect("it runs");
        refuses(&mut run);
    }
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    assert!(hold(&run).refused.is_some());
    assert!(!hold(&run).is_wrong(), "the site carries it on");

    run.core
        .set_site_policy(policy(OnMismatch::Wait, LadenCancel::default()));
    refuses(&mut run);
    let mission = run.mission();
    let resumed = run.core.resume_held(mission);
    assert_eq!(resumed, Err(HoldError::PayloadMismatched));
    for _ in 0..3 {
        refuses(&mut run);
    }
    redirects(&mut run, "P-NEW").expect("sent on");
    ends_wrong_at(&mut run, "P-NEW");
}

/// Known by a person's word, the payload has its work go on, and the robot is offered that and
/// not the move to a wait node it had refused. Refusing the work as well it is held, and a
/// person may say otherwise where the payload is.
#[test]
fn a_robot_that_stays_in_the_dock_is_offered_its_work_once_the_payload_is_known() {
    let mut run = said_aboard_and_unread();
    let mission = run.mission();
    let named = NAMED.expect("the order names one");
    let entered = run.core.confirm_payload_id(mission, named, None);
    assert!(entered.expect("it waits for one").went_on);
    for _ in 0..=15 {
        run.core.clock.advance(900).expect("it runs");
        refuses(&mut run);
    }
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    let row = run.core.held_missions().remove(0);
    assert_eq!(row.stopped_in.as_deref(), Some("pick"));
    assert!(row.can_resume);
}

/// Once the hold is over, whoever ended it, the robot is not offered the move to a wait node it
/// did not take any more: that was for the payload of work that is no more.
#[test]
fn a_wait_move_the_robot_did_not_take_ends_with_the_hold_it_was_for() {
    for by_person in [true, false] {
        let mut run = said_aboard_and_unread();
        let waits = |run: &Run| run.core.wait_moves.get(&run.robot).map(|wait| wait.task);
        let refused = waits(&run).expect("it is asked to wait");
        if by_person {
            let mission = run.mission();
            let settled = run.core.settle_held(mission, &Settlement::Unknown);
            settled.expect("it is held");
        } else {
            let on_cancel = LadenCancel::AcceptHold;
            run.core
                .set_site_policy(policy(OnMismatch::Wait, on_cancel));
            run.host.cancel_request(ORDER, "m-1");
            run.load = Some(false);
            for _ in 0..3 {
                refuses(&mut run);
            }
        }
        assert!(run.core.held().is_empty(), "by a person: {by_person}");
        assert_ne!(waits(&run), Some(refused), "by a person: {by_person}");
    }
}

/// Found at the equipment after all, there is no payload aboard to name: the pick goes out
/// again and asks for a reading of its own. Aboard, it waits for its id as before.
#[test]
fn an_unread_payload_found_at_the_equipment_after_all_is_picked_and_read_again() {
    for restarts in [false, true] {
        let mut run = said_aboard_and_unread();
        if restarts {
            restarted(&mut run, policy(OnMismatch::Wait, LadenCancel::default()));
            refuses(&mut run);
        }
        let mission = run.mission();
        let row = run.core.held_missions().remove(0);
        assert_eq!(row.stopped_in.as_deref(), Some("pick"));
        assert!(row.can_resume);
        for found in [None, Some(PayloadFound::OnRobot)] {
            let refused = run.core.resume_from(mission, found, &[]);
            assert_eq!(refused, Err(HoldError::PayloadUnread));
        }
        assert!(hold(&run).unread);

        run.hears();
        let found = Some(PayloadFound::AtEquipment);
        assert_eq!(run.core.resume_from(mission, found, &[]), Ok(run.robot));
        let told = run.hears().pop().expect("the upstream is told");
        let not_scanned = identity(NAMED, None, HostIdentityState::NotScanned);
        assert_eq!(told.payload_identity, not_scanned);
        let sent = (0..4).find_map(|_| run.tick().dispatches.pop());
        let again = sent.expect("the pick goes out").spec;
        assert_eq!((again.task_type.as_str(), again.attempt), ("pick", 2));
        assert!(again.scan.is_some());
        assert!(standing(&run, PAYLOAD_ID_UNREAD_CODE).is_none());
        run.reads = Some(read_on_try(again.task_id, 2, NAMED));
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed);
        let read = identity(NAMED, NAMED, HostIdentityState::Match);
        assert_eq!(end.payload_identity, read);
    }
}

/// Seated and not read, and the pick failed after that. Said to be at the equipment, the payload
/// is picked again and read anew. Nothing else said of it answers for its identifier, and one
/// known to be another payload is not picked again.
#[test]
fn an_unread_payload_of_a_failed_pick_is_picked_again_from_the_equipment() {
    for (restarts, known_wrong) in [(false, false), (true, false), (false, true)] {
        let mut run = running(&PICK_AND_DROP);
        run.reads_labels = true;
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, None));
        run.tick();
        fails_at(&mut run, TransferPhase::During, PayloadHolder::Unknown);
        assert!(hold(&run).unread);
        if restarts {
            restarted(&mut run, policy(OnMismatch::Wait, LadenCancel::default()));
            run.tick();
        }
        let mission = run.mission();
        if known_wrong {
            let entered = run.core.confirm_payload_id(mission, "C-2", None);
            entered.expect("taken");
        }
        let row = run.core.held_missions().remove(0);
        assert_eq!(row.can_resume, !known_wrong);
        let refusal = if known_wrong {
            HoldError::PayloadMismatched
        } else {
            HoldError::PayloadUnread
        };
        for found in [
            None,
            Some(PayloadFound::OnRobot),
            Some(PayloadFound::Between),
        ] {
            let refused = run.core.resume_from(mission, found, &[]);
            assert_eq!(refused, Err(refusal), "{found:?}");
        }
        let found = Some(PayloadFound::AtEquipment);
        let resumed = run.core.resume_from(mission, found, &[]);
        if known_wrong {
            assert_eq!(resumed, Err(refusal));
            continue;
        }
        assert_eq!(resumed, Ok(run.robot));
        assert!(run.core.held().is_empty());
        let sent = (0..4).find_map(|_| run.tick().dispatches.pop());
        let again = sent.expect("the pick goes out").spec;
        assert_eq!((again.task_type.as_str(), again.attempt), ("pick", 2));
        assert!(again.scan.is_some());
        run.reads = Some(read_on_try(again.task_id, 2, NAMED));
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Completed);
        let read = identity(NAMED, NAMED, HostIdentityState::Match);
        assert_eq!(end.payload_identity, read);
    }
}

/// The robot that took the drive to the wait node comes out of the dock with the payload:
/// there is nothing to take back, though it stands there still.
#[test]
fn an_unread_payload_on_its_way_to_wait_is_not_picked_again() {
    let mut run = said_aboard_and_unread();
    run.sets_off_to_wait();
    let row = run.core.held_missions().remove(0);
    assert_eq!((row.stopped_in, row.can_resume), (None, false));
    let mission = run.mission();
    let found = Some(PayloadFound::AtEquipment);
    let refused = run.core.resume_from(mission, found, &[]);
    assert_eq!(refused, Err(HoldError::PayloadUnread));
    run.stands_held_at_the_wait_node();
}

/// Known to be another payload, it is not picked up again wherever it is found: it is sent
/// on or settled, as after any pick that stopped.
#[test]
fn a_wrong_payload_found_at_the_equipment_after_all_is_settled() {
    let mut run = said_aboard_and_unread();
    let mission = run.mission();
    let wrong = WRONG.expect("an id");
    let entered = run
        .core
        .confirm_payload_id(mission, wrong, Some("kim"))
        .expect("taken");
    assert!(!entered.went_on);
    let before = run.core.missions()[0].clone();
    for found in [PayloadFound::AtEquipment, PayloadFound::OnRobot] {
        let refused = run.core.resume_from(mission, Some(found), &[]);
        assert_eq!(refused, Err(HoldError::PayloadMismatched));
    }
    assert_eq!(run.core.missions()[0], before);
    let settled = Settlement::ReturnedToOrigin;
    run.core.settle_held(mission, &settled).expect("held");
    assert_eq!(end(&run).state, HostOrderState::Failed);
}
