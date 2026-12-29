//! Where the upstream is told a payload is: at the port of the pick or drop that says so, and
//! not where the robot drove before the one or after the other.

use super::super::refused_cancels::tests::{ORDER, Run, core_of};
use super::super::tests::through_the_ledger;
use super::super::{EndReason, HeldOutcome, HostOrderState, LadenCancel, Settlement};
use crate::ids::MissionId;
use probe_host_interface::HostStepKind::{self, Drop, Move, Pick};
use probe_host_interface::{HostPayloadEvidence, HostPayloadLocation, OrderStatusReport};

/// Drives before the pick and after the drop, to nodes neither is at.
const ROUND: [(HostStepKind, &str); 4] =
    [(Move, "W"), (Pick, "P-SRC"), (Drop, "P-DST"), (Move, "A")];

fn run_of(steps: &[(HostStepKind, &str)]) -> Run {
    Run::of(core_of(LadenCancel::RefuseContinue, true), steps)
}

fn origin(at: &str) -> HostPayloadLocation {
    let target = Some(at.to_owned());
    HostPayloadLocation::Origin { target }
}

fn destination(at: &str) -> HostPayloadLocation {
    let target = Some(at.to_owned());
    HostPayloadLocation::Destination { target }
}

fn evidence(told: &OrderStatusReport) -> Option<HostPayloadEvidence> {
    told.payload_grounds.as_ref().and_then(|g| g.evidence)
}

/// A completed order's payload is where it was put down, known by that drop, also where a
/// fleet started again saw to the rest of the work.
#[test]
fn a_completed_order_has_its_payload_where_it_was_put_down() {
    let mut run = run_of(&[(Pick, "P-SRC"), (Drop, "P-DST")]);
    let by_the_drop = evidence(&run.runs_to_its_end());
    assert!(by_the_drop.is_some());
    for restarts in [false, true] {
        let mut run = run_of(&ROUND);
        // To the wait node, to the pickup, to the drop, and away.
        run.until("navigate", 4);
        if restarts {
            let snapshot = through_the_ledger(&run.core, &[]);
            let mut core = core_of(LadenCancel::RefuseContinue, true);
            core.set_host(Box::new(run.host.clone()));
            core.restore(snapshot);
            run.core = core;
        }
        let told = run.runs_to_its_end();
        assert_eq!(told.state, HostOrderState::Completed);
        assert_eq!(
            told.payload_location,
            Some(destination("P-DST")),
            "{restarts}"
        );
        assert_eq!(evidence(&told), by_the_drop, "{restarts}");
    }
}

/// Withdrawn, the payload is where it was picked until the robot comes to the pick, whatever
/// the robot drove to before, and where it was put down once that is done.
#[test]
fn a_withdrawn_order_has_its_payload_at_the_port_it_is_at() {
    for (nth, at) in [
        (1, origin("P-SRC")),
        (2, origin("P-SRC")),
        (4, destination("P-DST")),
    ] {
        let mut run = run_of(&ROUND);
        run.until("navigate", nth);
        let (_, told) = run.withdraw("m-1");
        assert!(
            told.iter().all(|r| r.cancel_refusal.is_none()),
            "drive {nth}: {told:?}"
        );
        let end = run.runs_to_its_end();
        assert_eq!(end.state, HostOrderState::Cancelled, "drive {nth}");
        assert_eq!(end.payload_location, Some(at), "drive {nth}");
    }
}

/// A person settles held work: taken where it goes, the payload is at the drop's port, and
/// taken back at the pick's.
#[test]
fn a_settled_payload_is_at_the_port_a_person_took_it_to() {
    for (settlement, at) in [
        (Settlement::Delivered, destination("P-DST")),
        (Settlement::ReturnedToOrigin, origin("P-SRC")),
    ] {
        for steps in [&ROUND[..], &ROUND[1..3]] {
            let mut run = run_of(steps);
            run.until("drop", 1);
            let mission = run.mission();
            let id = MissionId::from_uuid(mission);
            run.core
                .try_hold(id, EndReason::TaskFailed, HeldOutcome::MissionFailed)
                .expect("it may carry");
            run.core.settle_held(mission, &settlement).expect("held");
            let told = run.host.status_of(ORDER).expect("told");
            assert_eq!(
                told.payload_location,
                Some(at.clone()),
                "{settlement:?} {steps:?}"
            );
            assert_eq!(evidence(&told), Some(HostPayloadEvidence::Person));
        }
    }
}

/// An order that ends with its payload aboard has it on the robot, wherever that drove.
#[test]
fn an_order_that_puts_nothing_down_has_its_payload_on_the_robot() {
    let mut run = run_of(&[(Pick, "P-SRC"), (Move, "A")]);
    let told = run.runs_to_its_end();
    let robot_id = run.robot;
    assert_eq!(
        told.payload_location,
        Some(HostPayloadLocation::OnRobot { robot_id })
    );
}
