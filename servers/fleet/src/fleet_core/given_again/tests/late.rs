//! What the robot that had the work says of it once another has it.

use super::super::super::tests::task_mismatch;
use super::super::super::{HostOrderState, Interrupt, RobotTaskEvent, TaskState, Uuid};
use super::bench::{PICK_AND_DROP, Site};

/// The work broken off by `R-1` for a breaker, whose robot drives on, and taken by `R-2`.
/// Returns the site with the first task and the one that took its place.
fn taken_by_the_other() -> (Site, Uuid, Uuid) {
    let mut site = Site::new(PICK_AND_DROP);
    let first = site.first_on_its_way();
    site.bots[0].obeys = false;
    site.bots[0].tripped = true;
    site.bots[1].free = true;
    site.ticks(2);
    let second = site.sent.last().expect("sent");
    assert_eq!(second.robot, site.bots[1].id);
    let second = second.task;
    (site, first, second)
}

/// The first robot's word of how its old task ended comes late, by an event or in the list of
/// what it finished. It ends nothing of the other's, which goes on to pick the payload up.
#[test]
fn a_late_word_of_the_old_task_ends_nothing_of_the_new_one() {
    for word in ["completed", "failed", "listed"] {
        let (mut site, first, second) = taken_by_the_other();
        let robot_id = site.bots[0].id;
        site.bots[0].on = None;
        match word {
            "completed" => site.bots[0].say(RobotTaskEvent::TaskCompleted {
                robot_id,
                task_id: first,
            }),
            "failed" => site.bots[0].ends_with(first, "path_failed"),
            _ => site.bots[0].completed = vec![first],
        }
        site.ticks(2);
        let on = site.core.find_task(second).expect("the new task");
        assert_eq!(on.state(), TaskState::InProgress, "{word}");
        assert_eq!(site.bound(), Some(site.bots[1].id), "{word}");
        assert_eq!(site.notes().len(), 1, "{word}: broken off once");
        let told = site.runs_to_its_end();
        assert_eq!(told.state, HostOrderState::Completed, "{word}");
        assert_eq!(site.picked_by(), [site.bots[1].id], "{word}");
        assert!(site.core.held().is_empty(), "{word}");
    }
}

/// The stop of the old task never gets to the first robot, which drives on. A person is
/// called to it and it is given no other work; the other has the payload all the same.
#[test]
fn a_robot_the_stop_does_not_reach_is_for_a_person() {
    let (mut site, first, _) = taken_by_the_other();
    let robot = site.bots[0].id;
    let stop = Interrupt::CancelTask { task_id: first };
    site.core.interrupt_undelivered(robot, &stop);
    site.bots[0].tripped = false;
    site.wait(6_000);
    assert_eq!(
        task_mismatch(&site.core, robot).as_deref(),
        Some("ended_kept")
    );
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(site.picked_by(), [site.bots[1].id]);
    assert_eq!(site.drives_of(robot), ["M"], "nothing more");
}
