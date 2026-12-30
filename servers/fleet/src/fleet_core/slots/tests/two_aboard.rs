//! What one piece of a robot's work does to another, where the robot has slots for both.

use super::super::super::Task;
use super::super::super::tests::{handshake_report, nav_mission_to};
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};

use super::*;
use crate::ids::MissionId;
use crate::payload_hold::{
    EndReason, Grounds, HeldOutcome, HoldError, PayloadEvidence, PayloadFound,
};

/// The robot of `site` with the first of `steps` done for an order and nothing more of it out,
/// and sent on a drive of another order's. Returns the first order's mission and the drive.
fn drives_for_another(
    site: &mut Site,
    steps: Vec<(HostStepKind, &str)>,
    done: &str,
) -> (MissionId, Uuid) {
    pinned_steps_order(&mut site.core, "ONE", "R-1", steps);
    let first = finishes(site, done);
    site.unfit = true;
    assert!(site.tick().is_empty(), "nothing more goes out");

    let robot = site.robot;
    let (other, drive) = nav_mission_to("A");
    let mission = other.id();
    site.core.submit_mission(other).expect("submitted");
    site.core.mission_robot.insert(mission, robot);
    let way = vec!["M".to_owned(), "A".to_owned()];
    site.core.take_route(robot, drive, way, None);
    site.core.confirm_dispatch(drive, robot);
    assert_eq!(site.core.task_robot.get(&drive), Some(&robot));
    (first, drive)
}

/// Has the robot of `site` finish its order's first task of the type `done`, which the next tick
/// hears of. Returns the order's mission.
fn finishes(site: &mut Site, done: &str) -> MissionId {
    let sent = site.does("A1", Some(done));
    let (robot_id, task_id) = (site.robot, sent.last().expect("sent").task_uuid);
    site.core.confirm_dispatch(task_id, robot_id);
    site.pending = vec![
        RobotTaskEvent::TaskStarted { robot_id, task_id },
        RobotTaskEvent::TaskCompleted { robot_id, task_id },
    ];
    site.core.mission_of_task(task_id).expect("its mission")
}

/// Whether the robot of `site` is held to the way of `drive`.
fn is_on_the_way_of(site: &Site, drive: Uuid) -> bool {
    let head = site.core.route_heads.get(&site.robot);
    site.core.route_of(site.robot).is_some() && head.is_some_and(|head| head.task == drive)
}

fn pick_and_drop() -> Vec<(HostStepKind, &'static str)> {
    vec![(Pick, "M"), (Drop, "B")]
}

/// Work held leaves its robot the way it drives for other work: the fleet would not know where
/// the robot goes, and would let others into its way.
#[test]
fn work_held_leaves_the_way_driven_for_other_work() {
    let causes = [
        EndReason::UpstreamCancel,
        EndReason::HeldByPerson,
        EndReason::RestoredUnclaimed,
    ];
    for cause in causes {
        let mut site = Site::new();
        let (first, drive) = drives_for_another(&mut site, pick_and_drop(), "pick");
        let stops = site
            .core
            .try_hold(first, cause, HeldOutcome::MissionFailed)
            .expect("its payload is aboard");
        assert!(stops.is_empty(), "nothing of it is out: {stops:?}");
        assert!(site.core.held().contains_key(&first));
        assert!(is_on_the_way_of(&site, drive), "{cause:?}");
    }
}

/// So does an order set aside for the runs that died with it.
#[test]
fn an_order_set_aside_leaves_the_way_driven_for_other_work() {
    let mut site = Site::new();
    let (first, drive) = drives_for_another(&mut site, pick_and_drop(), "pick");
    let order = site.core.order_of_mission(first.as_uuid()).expect("order");
    let (held, _) = site.core.quarantine_order(order);
    assert_eq!(held, 1);
    assert!(is_on_the_way_of(&site, drive));
}

/// So does work with nothing aboard that its robot did not take back.
#[test]
fn work_not_taken_back_leaves_the_way_driven_for_other_work() {
    let mut site = Site::new();
    let steps = vec![(Move, "M"), (Move, "B")];
    let (first, drive) = drives_for_another(&mut site, steps, "navigate");
    let robot = Some(site.robot);
    site.core.end_unclaimed_mission(first, robot, &[], "gone");
    assert!(!site.core.held().contains_key(&first), "nothing is aboard");
    assert!(is_on_the_way_of(&site, drive));
}

/// Work held takes with it the way its robot drives for it, whether the drive is called what it
/// went out as or by another name since.
#[test]
fn work_held_ends_its_own_way_whatever_its_drive_is_called() {
    for renamed in [false, true] {
        let mut site = Site::new();
        pinned_steps_order(&mut site.core, "ONE", "R-1", pick_and_drop());
        let mission = finishes(&mut site, "pick");
        let on = site.tick();
        let drive = on.first().expect("the drive to B").task_uuid;
        site.core.confirm_dispatch(drive, site.robot);
        assert!(is_on_the_way_of(&site, drive));
        if renamed {
            let old = site.core.find_task(drive).expect("the drive").id();
            let again = Task::new("navigate").with_target("B");
            site.core.replace_task(mission, old, again);
        }
        let (cause, outcome) = (EndReason::UpstreamCancel, HeldOutcome::MissionFailed);
        let held = site.core.try_hold(mission, cause, outcome);
        assert!(held.is_some());
        assert!(
            site.core.route_of(site.robot).is_none(),
            "renamed: {renamed}"
        );
    }
}

/// `site`, with a payload an earlier order left in A1, on the step `until` of an order that
/// works A2. Returns the step, which the robot took.
fn works_beside_a_payload(until: &str) -> (Site, Uuid) {
    let mut site = Site::new();
    site.runs("LEFT", vec![(Pick, "M")], "A1", None);
    let (sent, _) = site.runs("TWO", pick_and_drop(), "A2", Some(until));
    let step = sent.last().expect("sent").task_uuid;
    site.core.confirm_dispatch(step, site.robot);
    (site, step)
}

/// A pick or drop is borne out by the sensor of its own slot, not by what another holds.
#[test]
fn a_step_is_borne_out_by_the_sensor_of_its_own_slot() {
    let (aboard, off, unread) = (Some(true), Some(false), None);
    let cases = [
        ("drop", off, true),
        ("drop", aboard, false),
        ("pick", aboard, true),
        ("pick", unread, false),
    ];
    for (kind, read, agreed) in cases {
        let (mut site, task_id) = works_beside_a_payload(kind);
        let robot_id = site.robot;
        site.reads = vec![("A1", aboard), ("A2", read)];
        site.tick();
        site.pending = vec![RobotTaskEvent::TaskCompleted { robot_id, task_id }];
        site.tick();
        let step = site.core.find_task(task_id).expect("the step");
        assert_eq!(step.load_agreed(), agreed, "{kind} with A2 read {read:?}");
    }
}

/// So is where the payload of a failed handshake is, held or not: what another slot holds
/// proves nothing of it.
#[test]
fn a_failed_handshake_is_told_by_the_sensor_of_its_own_slot() {
    for (read, evidence) in [
        (None, PayloadEvidence::Progress),
        (Some(true), PayloadEvidence::RobotSensor),
    ] {
        let (mut site, pick) = works_beside_a_payload("pick");
        site.reads = vec![("A1", Some(true)), ("A2", read)];
        site.tick();
        let report = handshake_report(TransferPhase::After, PayloadHolder::Robot);
        site.core.handshake_failures.insert(pick, report);
        let mission = site.core.mission_of_task(pick).expect("its mission");
        let evidence_of = |grounds: Option<Grounds>| grounds.map(|g| g.evidence);

        let (_, judged) = site.core.may_carry(mission).expect("it may be aboard");
        assert_eq!(judged.judgement, Present);
        assert_eq!(evidence_of(judged.at.grounds), Some(evidence), "{read:?}");
        let ending = site.core.order_place(&[mission]);
        assert_eq!(evidence_of(ending.grounds), Some(evidence), "{read:?}");
    }
}

/// A payload people take off is known to be gone as soon as its slot reads empty, while the
/// robot goes on with its other work: that is neither held nor stopped for it.
#[test]
fn a_held_payload_taken_off_is_noticed_while_the_robot_does_other_work() {
    let mut site = Site::new();
    let (first, drive) = drives_for_another(&mut site, pick_and_drop(), "pick");
    let (cause, outcome) = (EndReason::HeldByPerson, HeldOutcome::MissionFailed);
    site.core.try_hold(first, cause, outcome).expect("held");
    for (read, now) in [(Some(true), Present), (Some(false), Unknown)] {
        site.reads = vec![("A1", read), ("A2", None)];
        let mut input = site.input();
        input.reported_task = Some(drive);
        input.reported_executing = Some(drive);
        site.core.begin_tick(&[input]);
        site.core.finish_tick();
        assert_eq!(site.core.held()[&first].judgement, now, "{read:?}");
    }
    assert_eq!(site.core.held().len(), 1, "the other work is not held");
    assert_eq!(site.core.task_robot.get(&drive), Some(&site.robot));
    assert!(is_on_the_way_of(&site, drive));
}

/// Work held in a drop its robot was told no slot for, beside a payload an earlier order left in
/// A1, which is read there; the sensor of A2 reads `read`.
fn held_in_no_known_slot(read: Option<bool>) -> (Site, MissionId) {
    let mut site = Site::new();
    site.runs("LEFT", vec![(Pick, "M")], "A1", None);
    let (sent, _) = site.runs("TWO", pick_and_drop(), "", Some("drop"));
    let drop = sent.last().expect("the drop").task_uuid;
    site.core.confirm_dispatch(drop, site.robot);
    let mission = site.core.mission_of_task(drop).expect("its mission");
    let (cause, outcome) = (EndReason::HeldByPerson, HeldOutcome::MissionFailed);
    site.core.try_hold(mission, cause, outcome).expect("held");
    site.reads = vec![("A1", Some(true)), ("A2", read)];
    site.tick();
    (site, mission)
}

/// A payload in a slot nobody was told is not taken to be aboard for what another slot holds,
/// and is where a slot reads loaded that nothing accounts for.
#[test]
fn a_payload_in_no_known_slot_is_not_read_aboard_by_that_of_another() {
    for (read, now) in [
        (Some(false), Unknown),
        (None, Unknown),
        (Some(true), Present),
    ] {
        let (site, mission) = held_in_no_known_slot(read);
        assert_eq!(site.core.held()[&mission].judgement, now, "{read:?}");
    }
}

/// Nor is a person's word that it was put down refused for what another slot holds.
#[test]
fn a_person_may_say_a_payload_is_put_down_beside_another() {
    for (read, taken) in [(Some(false), true), (Some(true), false)] {
        let (mut site, mission) = held_in_no_known_slot(read);
        let inputs = [site.input()];
        let found = Some(PayloadFound::AtEquipment);
        let said = site.core.resume_from(mission.as_uuid(), found, &inputs);
        let refused = said == Err(HoldError::PayloadReadAboard);
        let case = format!("{read:?}: {said:?}");
        assert_eq!((said.is_ok(), refused), (taken, !taken), "{case}");
    }
}
