//! Why an order or mission ended, as the timeline says it: by the code the order ledger keeps the
//! order's end under, whatever the event's own sentence is.

use super::super::refused_cancels::tests::{ORDER, Run, core_of};
use super::super::tests::{declare_pallet, through_the_ledger};
use super::super::{EndReason, HeldOutcome, HostOrderState, LadenCancel, Settlement};
use crate::ids::MissionId;
use crate::wire::FleetEvent;
use probe_host_interface::HostEndReason;
use probe_host_interface::HostStepKind::{Drop, Pick};

fn run() -> Run {
    let core = core_of(LadenCancel::AcceptHold, true);
    Run::of(core, &[(Pick, "P-SRC"), (Drop, "P-DST")])
}

/// The kinds and codes of the events that say an order or mission ended, in order. That of the
/// order is the one its ledger row gets.
fn ends(run: &Run) -> Vec<(String, Option<String>)> {
    let events = run.core.event_log().events().iter();
    let ends: Vec<(String, Option<String>)> = events
        .map(FleetEvent::from_event)
        .filter(|e| {
            let of = e.kind.trim_start_matches("Order");
            ["Completed", "Failed", "Cancelled"].contains(&of.trim_start_matches("Mission"))
        })
        .map(|e| (e.kind, e.end_reason))
        .collect();
    let told = run.host.status_of(ORDER).filter(|r| r.state.is_final());
    let Some(told) = told else {
        panic!("its end is not told: {ends:?}");
    };
    let of_order: Vec<_> = ends
        .iter()
        .filter(|(k, _)| k.starts_with("Order"))
        .collect();
    assert_eq!(of_order.len(), 1, "{ends:?}");
    assert_eq!(of_order[0].1, told.fleet_reason, "{ends:?}");
    ends
}

fn said(kinds: &[&str], reason: Option<&str>) -> Vec<(String, Option<String>)> {
    let kinds = kinds.iter();
    kinds
        .map(|kind| ((*kind).to_owned(), reason.map(str::to_owned)))
        .collect()
}

/// Held with its payload aboard, for a failed task.
fn held() -> Run {
    let mut run = run();
    run.until("drop", 1);
    let mission = MissionId::from_uuid(run.mission());
    let held = run
        .core
        .try_hold(mission, EndReason::TaskFailed, HeldOutcome::MissionFailed);
    assert!(held.is_some(), "it may carry");
    run
}

/// Work that ran its course ended for no reason of its own.
#[test]
fn a_plain_completion_has_no_reason() {
    let mut run = run();
    run.runs_to_its_end();
    assert_eq!(
        ends(&run),
        said(&["MissionCompleted", "OrderCompleted"], None)
    );
}

#[test]
fn work_a_robot_failed_says_so() {
    let mut run = run();
    run.until("navigate", 1);
    let (task, _) = run.on.take().expect("on its way");
    run.core.on_its_last_try();
    run.fails(task, "a wheel is stuck", None);
    run.tick();
    run.tick();
    let failed = said(&["MissionFailed", "OrderFailed"], Some("task_failed"));
    assert_eq!(ends(&run), failed);
}

#[test]
fn work_no_robot_reclaimed_says_so() {
    let mut run = run();
    run.until("navigate", 1);
    let mission = MissionId::from_uuid(run.mission());
    // It drives to the pickup with something else aboard, or the work would go out again.
    run.core.laden.insert(run.robot);
    run.core.end_unclaimed_mission(mission, None, &[], "gone");
    let unclaimed = Some("restored_unclaimed");
    assert_eq!(
        ends(&run),
        said(&["MissionFailed", "OrderFailed"], unclaimed)
    );
}

#[test]
fn a_withdrawn_order_says_who_withdrew_it() {
    let mut run = run();
    run.until("navigate", 1);
    run.withdraw("m-1");
    run.runs_to_its_end();
    assert_eq!(
        ends(&run),
        said(&["OrderCancelled"], Some("upstream_cancel"))
    );
}

/// An overdue order ends at once, or as a person settles it where it was held for its payload.
#[test]
fn an_overdue_order_says_so() {
    for aboard in [false, true] {
        let mut run = run();
        declare_pallet(&mut run.core, Some(3_600));
        run.until("navigate", if aboard { 2 } else { 1 });
        run.core.clock.advance(3_600_000).expect("the limit passes");
        run.tick();
        let mut kinds = vec!["OrderFailed"];
        if aboard {
            let settled = Settlement::ReturnedToOrigin;
            run.core.settle_held(run.mission(), &settled).expect("held");
            kinds.push("MissionFailed");
        } else {
            run.runs_to_its_end();
        }
        assert_eq!(
            ends(&run),
            said(&kinds, Some("deadline_exceeded")),
            "{aboard}"
        );
    }
}

/// Work a person took to its destination was ended by that person. Settled any other way it
/// ended for what held it, also where the upstream withdrew it since.
#[test]
fn settled_work_says_what_ended_it() {
    let mut run = held();
    let settled = run.core.settle_held(run.mission(), &Settlement::Delivered);
    settled.expect("held");
    let by_person = Some("settled_by_person");
    let completed = said(&["MissionCompleted", "OrderCompleted"], by_person);
    assert_eq!(ends(&run), completed);

    let mut run = held();
    let settled = run.core.settle_held(run.mission(), &Settlement::Unknown);
    settled.expect("held");
    let failed = said(&["MissionFailed", "OrderFailed"], Some("task_failed"));
    assert_eq!(ends(&run), failed);

    let mut run = held();
    run.withdraw("m-1");
    let settled = run.core.settle_held(run.mission(), &Settlement::Unknown);
    settled.expect("held");
    let told = run.host.status_of(ORDER).expect("told");
    assert_eq!(told.state, HostOrderState::Cancelled);
    let withdrawn = Some("upstream_cancel");
    assert_eq!(
        ends(&run),
        said(&["OrderCancelled", "MissionFailed"], withdrawn)
    );
}

/// The code is the one the ledger's column holds for the same reason.
#[test]
fn a_reason_has_the_code_of_the_ledger() {
    use EndReason as Why;
    for reason in [
        Why::UpstreamCancel,
        Why::DeadlineExceeded,
        Why::OperatorCancel,
        Why::TaskFailed,
        Why::EmergencyStop,
        Why::CircuitBreaker,
        Why::RestoredUnclaimed,
        Why::SolutionStop,
        Why::WorldSwap,
        Why::SettledByPerson,
        Why::RestartSuspect,
        Why::PayloadMismatch,
    ] {
        let told = reason.told().expect("the upstream is told of it");
        assert_eq!(reason.code(), crate::ledger::snake_name(&told));
    }
    // Those the upstream hears otherwise, or not at all.
    assert_eq!(Why::PayloadUnread.code(), "payload_unread");
    assert_eq!(Why::HeldByPerson.code(), "held_by_person");
}

/// Work a person had held ended for that, told apart from a person's cancel. The upstream hears
/// one reason for both.
#[test]
fn work_a_person_had_held_is_told_apart_from_a_cancel() {
    let mut run = run();
    run.until("navigate", 2);
    let (task, _) = run.on.clone().expect("on its way");
    let robot = run.robot;
    let mut unheard = run.input();
    unheard.silent = true;
    unheard.available = false;
    unheard.reported_task = Some(task);
    let mission = run.mission();
    let put = run.core.hold_by_person(mission, &[unheard]);
    assert_eq!(put.expect("nobody hears it").0, robot);
    let mut again = core_of(LadenCancel::AcceptHold, true);
    again.restore(through_the_ledger(&run.core, &[]));
    let held = again.held().values().map(|hold| hold.cause);
    assert!(held.eq([EndReason::HeldByPerson]), "after a restart");
    let settled = run.core.settle_held(mission, &Settlement::Unknown);
    settled.expect("held");
    let failed = said(&["MissionFailed", "OrderFailed"], Some("held_by_person"));
    assert_eq!(ends(&run), failed);
    let told = run.host.status_of(ORDER).expect("told").end_reason;
    assert_eq!(told, Some(HostEndReason::OperatorCancel));
}

/// An order whose payload could not be read ended for that, which the ledger keeps and the
/// upstream is not told.
#[test]
fn an_order_with_its_payload_unread_keeps_why() {
    let mut run = run();
    run.until("drop", 1);
    let mission = MissionId::from_uuid(run.mission());
    let (cause, outcome) = (EndReason::PayloadUnread, HeldOutcome::MissionFailed);
    let held = run.core.try_hold(mission, cause, outcome);
    held.expect("it may carry");
    let settled = run.core.settle_held(run.mission(), &Settlement::Unknown);
    settled.expect("held");
    let failed = said(&["MissionFailed", "OrderFailed"], Some("payload_unread"));
    assert_eq!(ends(&run), failed);
    assert_eq!(run.host.status_of(ORDER).expect("told").end_reason, None);
}
