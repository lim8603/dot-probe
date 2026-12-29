//! Work given out again over a restart of the fleet.

use super::super::super::tests::{task_mismatch, tick_n};
use super::super::super::{DEFAULT_CLAIM_WINDOW_MS, HostOrderState, Interrupt};
use super::bench::{PICK_AND_DROP, Site};
use probe_host_interface::HostEndReason;
use probe_host_interface::HostStepKind::{Drop, Move, Pick};

/// A robot that does not come back in time after a restart leaves its work to another. Heard
/// at last, it names the task and the mission it had: it is told to stop, and has neither.
#[test]
fn work_no_robot_reclaimed_goes_to_another_that_keeps_it() {
    for free_before in [true, false] {
        let mut site = Site::new(PICK_AND_DROP);
        let first = site.first_on_its_way();
        site.restarts();
        site.bots[0].unheard = true;
        site.bots[1].free = free_before;
        site.wait(DEFAULT_CLAIM_WINDOW_MS);
        assert_eq!(site.last_told(), Some(HostOrderState::Processing));
        assert_eq!(site.notes()[0]["reason"], "restored_unclaimed");
        assert_eq!(site.sent.len(), if free_before { 2 } else { 1 });

        site.bots[0].unheard = false;
        site.bots[0].obeys = false;
        let back = site.tick();
        let cancel = Interrupt::CancelTask { task_id: first };
        let mut its = back.interrupts.iter();
        assert!(
            its.any(|i| i.robot_id == site.bots[0].id && i.interrupt == cancel),
            "{free_before}: it is told to stop"
        );
        site.bots[0].on = None;
        site.ticks(3);
        assert_ne!(site.bound(), Some(site.bots[0].id), "{free_before}");
        assert_eq!(task_mismatch(&site.core, site.bots[0].id), None);
        site.bots[1].free = true;
        let told = site.runs_to_its_end();
        assert_eq!(told.state, HostOrderState::Completed);
        assert_eq!(site.picked_by(), [site.bots[1].id]);
    }
}

/// Which robots failed the work, and that one of them is left out of it, are known to the
/// next run of the fleet.
#[test]
fn a_restart_goes_on_counting() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].fails("path_failed");
    site.ticks(2);
    site.restarts();
    site.wait(300_000);
    assert_eq!(site.sent.len(), 1, "the other is waited for");
    assert_eq!(site.bound(), None, "nor does the mission it names bind it");
    site.bots[1].free = true;
    site.ticks(2);
    assert_eq!(site.sent.last().expect("sent").robot, site.bots[1].id);
    site.restarts();
    site.tick();
    site.bots[1].fails("path_failed");
    site.ticks(3);
    let told = site.told();
    assert_eq!(told.state, HostOrderState::Failed);
    assert_eq!(told.end_reason, Some(HostEndReason::TaskFailed));
}

/// The time the only robot waits before it has the work again is waited out anew.
#[test]
fn a_restart_keeps_the_only_robot_waiting() {
    let mut site = Site::new(PICK_AND_DROP);
    site.bots.truncate(1);
    site.first_on_its_way();
    site.bots[0].fails("path_failed");
    site.ticks(2);
    site.restarts();
    site.wait(28_000);
    assert_eq!(site.sent.len(), 1);
    site.wait(2_000);
    assert_eq!(site.sent.len(), 2);
}

/// Drives done before the pickup are to be done again, so nothing of the work is under way
/// for a restarted fleet to wait for.
#[test]
fn drives_done_before_the_pickup_do_not_end_the_work_after_a_restart() {
    let mut site = Site::new(&[(Move, "W"), (Pick, "P-SRC"), (Drop, "P-DST")]);
    site.until_nth("navigate", 2);
    site.bots[0].fails("path_failed");
    site.ticks(2);
    site.restarts();
    site.wait(DEFAULT_CLAIM_WINDOW_MS);
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
    site.bots[1].free = true;
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(site.drives_of(site.bots[1].id), ["W", "M", "B"]);
}

/// A fleet that went down as a failure was in and nothing was made of it yet makes of it what
/// the run before would have.
#[test]
fn a_failure_the_run_before_left_is_judged() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].fails("path_failed");
    let input = site.bots[0].input();
    site.core.begin_tick(&[input]);
    site.restarts();
    let other = site.bots[1].input();
    tick_n(&mut site.core, 1, &[other]);
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
    assert_eq!(site.notes().len(), 1);
}
