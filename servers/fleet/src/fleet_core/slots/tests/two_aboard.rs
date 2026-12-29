//! What one piece of a robot's work does to another, where the robot has slots for both.

use super::super::super::Task;
use super::super::super::tests::nav_mission_to;
use super::*;
use crate::ids::MissionId;
use crate::payload_hold::{EndReason, HeldOutcome};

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
