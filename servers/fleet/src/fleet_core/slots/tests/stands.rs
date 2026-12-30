//! What held work of one slot does to the work of another: it keeps the robot where it is where
//! a payload hangs or the robot was stopped, and leaves the rest to go on otherwise.

use std::collections::HashSet;

use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};

use super::super::super::refused_cancels::tests::core_of;
use super::super::super::tests::handshake_report;
use super::super::super::{Hold, RobotFaultState};
use super::*;
use crate::ids::MissionId;
use crate::payload_hold::{EndReason, HeldOutcome, HoldError, PayloadFound, PutAway, RefusedWork};
use crate::site_policy::{LadenCancel, OnMismatch};

/// Takes an order `name` for the robot of `site` and has it do the steps before its first task of
/// the type `until` through `slot`, whatever else the robot has begun: the fleet gives it one
/// transfer at a time by itself. That task goes out where it is to be `on` it. Returns the
/// mission and the task.
fn begins(site: &mut Site, name: &str, slot: &str, until: &str, on: bool) -> (MissionId, Uuid) {
    let was_unfit = std::mem::replace(&mut site.unfit, true);
    let steps = vec![(Pick, "M"), (Drop, "B")];
    pinned_steps_order(&mut site.core, name, "R-1", steps);
    site.tick();
    let mission = site.core.missions.iter().last().expect("taken in").id();
    let robot_id = site.robot;
    loop {
        let live = site.core.missions.of_id(mission).expect("live");
        let order = live.dag().topological_order().expect("a dag");
        let mut tasks = order.into_iter().filter_map(|id| live.dag().task(id));
        let next = tasks.find(|t| t.state() == crate::task::TaskState::Pending);
        let next = next.expect("a step is left");
        let (task_id, kind) = (next.id().as_uuid(), next.task_type().to_owned());
        if kind == until && !on {
            site.unfit = was_unfit;
            return (mission, task_id);
        }
        if kind != "navigate" {
            let step = site.core.find_task_mut(task_id).expect("the step");
            step.note_slot(Some(slot.to_owned()));
        }
        site.core.confirm_dispatch(task_id, robot_id);
        if kind == until {
            site.unfit = was_unfit;
            return (mission, task_id);
        }
        site.pending = vec![
            RobotTaskEvent::TaskStarted { robot_id, task_id },
            RobotTaskEvent::TaskCompleted { robot_id, task_id },
        ];
        site.tick();
    }
}

/// The robot with the payload of one order in A2, and at the pick of another through A1, which
/// `read` reads in A2 once that is over. Returns the pick's mission, the laden one and the pick.
fn picks_beside_a_payload(read: Option<bool>) -> (Site, MissionId, MissionId, Uuid) {
    let mut site = Site::new();
    let (laden, _) = begins(&mut site, "LADEN", "A2", "drop", false);
    let (picks, pick) = begins(&mut site, "PICKS", "A1", "pick", true);
    site.reads = vec![("A1", None), ("A2", read)];
    (site, picks, laden, pick)
}

/// Has the pick fail, with `payload` where the robot's handshake left it.
fn fails(site: &mut Site, task_id: Uuid, phase: TransferPhase, payload: PayloadHolder) {
    site.pending = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: site.robot,
        task_id,
        error: "the transfer failed".into(),
        handshake: Some(handshake_report(phase, payload)),
        attempt: 0,
    }];
    site.tick();
}

fn held(site: &Site, mission: MissionId) -> Option<&Hold> {
    site.core.held().get(&mission)
}

/// A payload stuck on its way onto the robot keeps the robot there: the other aboard is held
/// with it, nothing goes out, and neither a person nor the tick has that one go on first.
#[test]
fn a_payload_stuck_midway_keeps_the_whole_robot() {
    for read in [Some(true), None] {
        let (mut site, picks, laden, pick) = picks_beside_a_payload(read);
        let (during, unknown) = (TransferPhase::During, PayloadHolder::Unknown);
        fails(&mut site, pick, during, unknown);
        for _ in 0..3 {
            assert!(site.tick().is_empty(), "{read:?}: nothing goes out");
        }
        let hold = held(&site, picks).expect("held");
        assert_eq!((hold.judgement, hold.held_with), (Unknown, None));
        let with = held(&site, laden).expect("held with it");
        assert_eq!(with.held_with, Some(picks));
        assert!(!with.resumable);
        let rows = site.core.held_missions();
        let row = rows.iter().find(|r| r.mission_id == laden.to_string());
        let row = row.expect("the console sees it");
        assert_eq!(row.held_with.as_ref(), Some(&picks.to_string()));
        assert_eq!(row.kept_by, row.held_with);

        let inputs = [site.input()];
        let said = site.core.resume_from(laden.as_uuid(), None, &inputs);
        assert_eq!(said, Err(HoldError::RobotStandsForAnother));
        let sent = (site.core).redirect_held(laden.as_uuid(), "A", None, &inputs);
        assert_eq!(sent, Err(HoldError::RobotStandsForAnother));

        // Seen to, the other goes on by its own evidence: by itself where its slot reads it.
        let back = Settlement::ReturnedToOrigin;
        site.core
            .settle_held(picks.as_uuid(), &back)
            .expect("settled");
        site.tick();
        assert_eq!(held(&site, laden).is_none(), read == Some(true), "{read:?}");
        if read.is_none() {
            assert!(held(&site, laden).expect("held").resumable);
            let inputs = [site.input()];
            let on_robot = Some(PayloadFound::OnRobot);
            let said = site.core.resume_from(laden.as_uuid(), on_robot, &inputs);
            assert_eq!(said, Ok(site.robot));
        }
        assert!(!site.tick().is_empty(), "{read:?}: it goes on");
    }
}

/// So does a stop of the robot itself, whatever its work was: what is aboard is seen to first.
#[test]
fn a_stop_of_the_robot_holds_all_it_carries() {
    let (stop, trip) = (EndReason::EmergencyStop, EndReason::CircuitBreaker);
    for (cause, fault, keeps) in [
        (stop, RobotFaultState::None, true),
        (trip, RobotFaultState::None, true),
        (EndReason::RestartSuspect, RobotFaultState::None, true),
        (EndReason::TaskFailed, RobotFaultState::Fault, true),
        (EndReason::TaskFailed, RobotFaultState::None, false),
    ] {
        let mut site = Site::new();
        let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
        let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
        let outcome = HeldOutcome::MissionFailed;
        site.core.try_hold(first, cause, outcome).expect("held");
        site.unfit = true;
        let mut input = site.input();
        input.reported_fault = fault;
        site.core.begin_tick(&[input]);
        site.core.finish_tick();
        let with = held(&site, second).map(|hold| (hold.cause, hold.held_with));
        assert_eq!(with, keeps.then_some((cause, Some(first))), "{cause:?}");
    }
}

/// What keeps the robot is told of apart from what a hold was made with: a fault that is over
/// keeps it no longer, though the work it stopped is held yet and the robot takes none.
#[test]
fn what_keeps_the_robot_now_is_told_apart_from_what_held_the_work() {
    let mut site = Site::new();
    let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
    let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
    let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
    site.core.try_hold(first, cause, outcome).expect("held");
    site.unfit = true;
    for (fault, keeper) in [
        (RobotFaultState::Fault, Some(first.to_string())),
        (RobotFaultState::None, None),
    ] {
        let mut input = site.input();
        input.reported_fault = fault;
        input.tripped = true;
        site.core.begin_tick(&[input]);
        site.core.finish_tick();
        let rows = site.core.held_missions();
        let row = |mission: MissionId| rows.iter().find(|r| r.mission_id == mission.to_string());
        let with = row(second).expect("held with it");
        assert_eq!(with.held_with, Some(first.to_string()), "{fault:?}");
        assert_eq!((&with.kept_by, with.resumable), (&keeper, false));
        assert_eq!(row(first).expect("held").kept_by, None, "{fault:?}");
    }
}

/// Work held for its own payload alone leaves the other to go on.
#[test]
fn a_hold_of_one_payload_leaves_the_other_to_go_on() {
    for cause in [
        EndReason::UpstreamCancel,
        EndReason::DeadlineExceeded,
        EndReason::PayloadMismatch,
        EndReason::PayloadUnread,
        EndReason::HeldByPerson,
    ] {
        let mut site = Site::new();
        let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
        let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
        let outcome = HeldOutcome::MissionFailed;
        site.core.try_hold(first, cause, outcome).expect("held");
        let sent = site.tick();
        assert!(held(&site, second).is_none(), "{cause:?}");
        let on: Vec<_> = sent.iter().map(|d| d.task_uuid).collect();
        let of_second = |task: &Uuid| site.core.mission_of_task(*task) == Some(second);
        assert!(
            !on.is_empty() && on.iter().all(of_second),
            "{cause:?}: {on:?}"
        );
    }
}

/// Work with nothing aboard yet waits for the robot that is kept, and is not held for it.
#[test]
fn work_with_nothing_aboard_waits_for_a_robot_that_is_kept() {
    let mut site = Site::new();
    let (second, _) = begins(&mut site, "TWO", "A2", "pick", false);
    let (first, pick) = begins(&mut site, "ONE", "A1", "pick", true);
    let (during, unknown) = (TransferPhase::During, PayloadHolder::Unknown);
    fails(&mut site, pick, during, unknown);
    for _ in 0..3 {
        assert!(site.tick().is_empty(), "nothing goes out");
    }
    assert!(held(&site, first).is_some());
    assert!(held(&site, second).is_none(), "nothing of it is aboard");
}

/// What held it stands with the work in the ledger, and a hold of its own has no word of it: the
/// row of a robot of one slot is as it was.
#[test]
fn a_hold_with_another_is_kept_in_the_ledger() {
    let (mut site, picks, laden, pick) = picks_beside_a_payload(Some(true));
    let (during, unknown) = (TransferPhase::During, PayloadHolder::Unknown);
    fails(&mut site, pick, during, unknown);
    site.tick();
    let row = |mission| serde_json::to_value(held(&site, mission).expect("held")).expect("json");
    assert!(row(picks).get("held_with").is_none());
    let kept: Hold = serde_json::from_value(row(laden)).expect("read back");
    assert_eq!(kept.held_with, Some(picks));
}

/// Work that does not leave the dock keeps the robot, and work refused for anything else does not.
#[test]
fn a_robot_that_does_not_leave_the_dock_is_kept() {
    for in_dock in [true, false] {
        let mut site = Site::new();
        let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
        let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
        let reason = "refused".to_owned();
        let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
        site.core.try_hold(first, cause, outcome).expect("held");
        let hold = site.core.held.get_mut(&first).expect("held");
        hold.refused = Some(RefusedWork { reason, in_dock });
        site.unfit = true;
        site.tick();
        assert_eq!(held(&site, second).is_some(), in_dock);
    }
}

/// Two that a stop of the robot held each for itself do not keep each other: both go on.
#[test]
fn two_held_by_the_same_stop_both_go_on() {
    let mut site = Site::new();
    let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
    let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
    let (cause, outcome) = (EndReason::EmergencyStop, HeldOutcome::MissionFailed);
    for mission in [first, second] {
        site.core.try_hold(mission, cause, outcome).expect("held");
    }
    site.reads = vec![("A1", Some(true)), ("A2", Some(true))];
    for _ in 0..3 {
        site.tick();
    }
    assert!(site.core.held().is_empty(), "{:?}", site.core.held());
}

/// Once what kept the robot is seen to, work held with it keeps nothing: other work goes on while
/// that waits for a person.
#[test]
fn work_held_with_another_keeps_nothing_itself() {
    let mut site = Site::new();
    let (third, _) = begins(&mut site, "THREE", "A1", "pick", false);
    let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
    let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
    let (cause, outcome) = (EndReason::EmergencyStop, HeldOutcome::MissionFailed);
    site.core.try_hold(first, cause, outcome).expect("held");
    assert!(site.tick().is_empty(), "the robot is kept");
    let done = Settlement::Delivered;
    site.core
        .settle_held(first.as_uuid(), &done)
        .expect("settled");
    site.tick();
    assert!(held(&site, second).is_some(), "it waits for a person");
    let kept = site.core.kept_robots(&[site.input()]);
    assert!(kept.is_empty(), "nothing keeps the robot from {third}");
}

/// Has a held mission wait for where its payload is to go, as one the upstream cancelled whose
/// payload the site keeps aboard.
fn waits_for_a_place(site: &mut Site, mission: MissionId) {
    let (cause, outcome) = (EndReason::UpstreamCancel, HeldOutcome::MissionFailed);
    site.core.try_hold(mission, cause, outcome).expect("held");
    let hold = site.core.held().get(&mission).expect("held");
    assert!(hold.waits_at_a_wait_node(), "{hold:?}");
}

/// The robot of `site` with the payloads of two orders, at the drop of each, on a floor with a
/// wait node to go to.
fn laden_twice() -> (Site, MissionId, MissionId) {
    let mut site = Site::new();
    site.core = core_of(LadenCancel::AcceptHold, true);
    site.declare(deck(&["A1", "A2"], &[]));
    let (first, _) = begins(&mut site, "ONE", "A1", "drop", false);
    let (second, _) = begins(&mut site, "TWO", "A2", "drop", false);
    (site, first, second)
}

/// A robot is not sent to a wait node with one payload while it has another to carry, nor while
/// one hangs: it would leave the port with that. With neither it goes, and what else it carries
/// is driven back to its port before it is put down.
#[test]
fn a_robot_goes_to_wait_only_once_nothing_else_of_its_is_left() {
    let none = HashSet::new();
    let (mut site, first, second) = laden_twice();
    waits_for_a_place(&mut site, first);
    site.core.send_held_to_wait(&[site.input()], &none);
    assert!(
        site.core.wait_moves.is_empty(),
        "the other is carried first"
    );

    let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
    site.core.try_hold(second, cause, outcome).expect("held");
    let refused = |in_dock| {
        Some(RefusedWork {
            reason: "refused".to_owned(),
            in_dock,
        })
    };
    site.core.held.get_mut(&second).expect("held").refused = refused(true);
    site.core.send_held_to_wait(&[site.input()], &none);
    assert!(site.core.wait_moves.is_empty(), "one hangs");

    site.core.held.get_mut(&second).expect("held").refused = refused(false);
    site.reads = vec![("A1", Some(true)), ("A2", Some(true))];
    let inputs = [site.input()];
    site.core.judge_readiness(&inputs);
    site.core.learn_load_of_holds(&inputs);
    site.core.send_held_to_wait(&[site.input()], &none);
    assert!(site.core.wait_moves.contains_key(&site.robot));
    for mission in [first, second] {
        let live = site.core.missions.of_id(mission).expect("live");
        let order = live.dag().topological_order().expect("a dag");
        let mut tasks = order.into_iter().filter_map(|id| live.dag().task(id));
        let next = tasks.find(|t| t.state() != crate::task::TaskState::Completed);
        assert_eq!(next.expect("a step is left").task_type(), "navigate");
    }
}

/// A wrong payload is not taken to the site's port while another keeps the robot where it is: it
/// is judged once that is seen to.
#[test]
fn a_wrong_payload_is_not_put_away_from_a_robot_that_is_kept() {
    for in_dock in [true, false] {
        let (mut site, first, second) = laden_twice();
        site.core.site.on_mismatch = OnMismatch::PutAway;
        site.core.site.put_away_at = Some("P-DST".to_owned());
        let outcome = HeldOutcome::PayloadMismatch;
        for (mission, cause) in [
            (first, EndReason::PayloadMismatch),
            (second, EndReason::TaskFailed),
        ] {
            site.core.try_hold(mission, cause, outcome).expect("held");
        }
        let hold = site.core.held.get_mut(&first).expect("held");
        (hold.mismatched, hold.put_away) = (true, Some(PutAway::Due));
        hold.judgement = Present;
        let reason = "refused".to_owned();
        let hold = site.core.held.get_mut(&second).expect("held");
        hold.refused = Some(RefusedWork { reason, in_dock });
        site.core.put_wrong_payloads_away(&[site.input()]);
        let put_off = held(&site, first).is_some_and(|h| h.put_away == Some(PutAway::PutOff));
        assert_eq!(put_off, in_dock);
    }
}
