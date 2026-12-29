//! Work that breaks off before its payload is taken on, and who does it then.

mod bench;
mod limits;
mod meets;
mod restarts;

use super::super::tests::{alarm_on, task_mismatch};
use super::super::{
    DEFAULT_CLAIM_WINDOW_MS, DISPATCH_REFUSED_CODE, HostOrderState, Interrupt, RobotFaultState,
};
use bench::{PICK_AND_DROP, Site};
use probe_fleet_interface::EMERGENCY_STOP;
use probe_host_interface::HostEndReason;
use probe_host_interface::HostStepKind::{Drop, Move, Pick, WorkInstruction};

/// A robot stopped by an emergency stop, or that fails its drive, on the way to the pickup
/// leaves the work to another, and the upstream hears of the end only.
#[test]
fn work_broken_off_on_the_way_to_the_pickup_is_done_by_another_robot() {
    for (error, reason) in [
        (EMERGENCY_STOP, "emergency_stop"),
        ("path_failed", "task_failed"),
    ] {
        let mut site = Site::new(PICK_AND_DROP);
        let first = site.first_on_its_way();
        if error == EMERGENCY_STOP {
            site.bots[0].fault = RobotFaultState::EmergencyStop;
        }
        site.bots[0].fails(error);
        site.bots[1].free = true;
        site.tick();
        assert_eq!(
            site.last_told(),
            Some(HostOrderState::Processing),
            "{reason}"
        );
        let told = site.runs_to_its_end();
        assert_eq!(told.state, HostOrderState::Completed, "{reason}");
        assert_eq!(site.picked_by(), [site.bots[1].id]);
        let again = site.notes();
        assert_eq!(again.len(), 1, "{again:?}");
        assert_eq!(again[0]["times"], "1");
        assert_eq!(again[0]["reason"], reason);
        assert_eq!(again[0]["robot"], site.bots[0].id.to_string());
        let second = site.sent.iter().find(|s| s.robot == site.bots[1].id);
        assert_ne!(second.expect("sent").task, first, "under another name");
    }
}

/// The robot that failed stands nearest and is free at once: the other goes all the same.
#[test]
fn the_robot_that_failed_is_not_given_the_work_while_another_can_do_it() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].at = (9.0, 0.0);
    site.bots[0].fails("path_failed");
    site.wait(300_000);
    assert_eq!(site.sent.len(), 1, "the other is busy, and is waited for");
    site.bots[1].free = true;
    site.tick();
    let last = site.sent.last().expect("sent");
    assert_eq!(last.robot, site.bots[1].id);
}

/// A robot whose breaker trips is told nothing as its work goes on without it, and says it
/// drives to the pickup all the while. Whether the other robot is free then or later, the work
/// never comes back to the first, and that one is told to stop.
#[test]
fn a_robot_with_a_tripped_breaker_does_not_take_its_work_back() {
    for free_after in [0, 5] {
        let mut site = Site::new(PICK_AND_DROP);
        let first = site.first_on_its_way();
        site.bots[0].obeys = false;
        site.bots[0].tripped = true;
        let mut stopped = 0;
        for at in 0..10 {
            site.bots[1].free |= at >= free_after;
            let decision = site.tick();
            let cancel = Interrupt::CancelTask { task_id: first };
            let its = decision.interrupts.iter();
            stopped += its
                .filter(|i| i.robot_id == site.bots[0].id && i.interrupt == cancel)
                .count();
            assert_ne!(site.bound(), Some(site.bots[0].id), "{free_after}: {at}");
        }
        assert_eq!(stopped, 1, "{free_after}: it is told to stop, once");
        assert_eq!(task_mismatch(&site.core, site.bots[0].id), None);
        assert_eq!(site.bound(), Some(site.bots[1].id));
        assert_eq!(site.notes()[0]["reason"], "circuit_breaker");
        // It lets go at last, off the way of the other.
        site.bots[0].on = None;
        let told = site.runs_to_its_end();
        assert_eq!(told.state, HostOrderState::Completed);
        assert_eq!(site.picked_by(), [site.bots[1].id]);
    }
}

/// A robot people took off the roster and that is not heard any more leaves the order open to
/// the others. One the order names is waited for.
#[test]
fn work_of_a_robot_off_the_roster_is_done_by_another() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].silent = true;
    site.bots[1].free = true;
    site.ticks(10);
    assert_eq!(site.sent.len(), 1, "it may come back");
    site.core.robot_taken_off(site.bots[0].id, 0);
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(site.picked_by(), [site.bots[1].id]);
    assert_eq!(site.notes()[0]["reason"], "restored_unclaimed");

    let mut site = Site::naming_the_first(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].silent = true;
    site.bots[1].free = true;
    site.core.robot_taken_off(site.bots[0].id, 0);
    site.ticks(20);
    assert_eq!(site.sent.len(), 1, "the order names it");
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
}

/// A robot that comes back without its work gives it up, and may have it again where it is
/// the only one, however often that happens.
#[test]
fn forgotten_work_goes_out_again_and_is_never_counted() {
    let mut site = Site::new(PICK_AND_DROP);
    site.bots.truncate(1);
    site.bots[0].full_fidelity = true;
    for times in 1..=5 {
        if site.bots[0].on.is_none() {
            site.until_on("navigate");
        }
        site.bots[0].on = None;
        site.wait(DEFAULT_CLAIM_WINDOW_MS);
        assert_eq!(site.notes().len(), times);
        assert_eq!(site.last_told(), Some(HostOrderState::Processing));
    }
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
}

/// A move takes no payload on, so it is given again from anywhere on its way, whole.
#[test]
fn a_move_with_nothing_to_carry_is_given_again() {
    let mut site = Site::moving(&[(Move, "W"), (Move, "P-DST")]);
    site.until_nth("navigate", 2);
    site.bots[0].fails("path_failed");
    site.bots[1].free = true;
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(site.drives_of(site.bots[1].id), ["W", "B"]);
}

/// Where the payload is, or may be, aboard the work is held for a person as ever.
#[test]
fn work_that_may_have_its_payload_aboard_is_held() {
    for (kind, nth) in [("pick", 1), ("navigate", 2), ("drop", 1)] {
        let mut site = Site::new(PICK_AND_DROP);
        site.until_nth(kind, nth);
        site.bots[0].fails("path_failed");
        site.bots[1].free = true;
        site.ticks(10);
        assert_eq!(site.core.held().len(), 1, "{kind} {nth}");
        assert!(site.notes().is_empty());
        assert!(site.drives_of(site.bots[1].id).is_empty());
    }
    // At the pickup, the pick yet to go out: a person may have loaded it.
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.does();
    site.bots[0].free = false;
    site.tick();
    site.bots[0].silent = true;
    site.bots[1].free = true;
    site.core.robot_taken_off(site.bots[0].id, 0);
    site.ticks(10);
    assert_eq!(site.core.held().len(), 1);
    assert!(site.drives_of(site.bots[1].id).is_empty());
}

/// People load the robot of a transport with no pick where its first drive ends. Whether it
/// came there is known where it says that the drive failed, and not where the work is taken
/// from it as it drives on or is not heard.
#[test]
fn work_people_load_is_given_again_on_the_robots_word_only() {
    let mut site = Site::new(&[]);
    site.first_on_its_way();
    site.bots[0].fails("path_failed");
    site.bots[1].free = true;
    site.ticks(3);
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
    assert_eq!(site.drives_of(site.bots[1].id), ["M"]);

    let mut site = Site::new(&[]);
    site.first_on_its_way();
    site.bots[0].tripped = true;
    site.bots[1].free = true;
    site.ticks(3);
    assert_eq!(site.last_told(), Some(HostOrderState::Failed));

    let mut site = Site::new(&[]);
    site.first_on_its_way();
    site.bots[0].silent = true;
    site.bots[1].free = true;
    site.core.robot_taken_off(site.bots[0].id, 0);
    site.ticks(10);
    assert!(site.drives_of(site.bots[1].id).is_empty());
}

/// A robot that reads a payload aboard, whosever that is, and one that begins by putting one
/// down leave it not certain that the payload stands at its pickup.
#[test]
fn work_of_a_robot_with_something_aboard_is_not_given_again() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].load = Some(true);
    site.bots[0].fails("path_failed");
    site.bots[1].free = true;
    site.ticks(3);
    assert_eq!(site.last_told(), Some(HostOrderState::Failed));
    assert!(site.notes().is_empty());

    let mut site = Site::naming_the_first(&[(Drop, "P-DST"), (Move, "P-SRC")]);
    site.bots[0].load = Some(true);
    site.until_nth("navigate", 1);
    site.bots[0].fails("path_failed");
    site.ticks(3);
    assert!(site.notes().is_empty());
}

/// A work instruction that was begun may not be one to do twice, which the fleet does not
/// know: the upstream hears of the end.
#[test]
fn work_with_an_instruction_begun_is_reported() {
    let steps = &[(WorkInstruction, "P-DST"), (Pick, "P-SRC"), (Drop, "P-DST")];
    for (kind, nth) in [("work_instruction", 1), ("navigate", 2)] {
        let mut site = Site::new(steps);
        site.until_nth(kind, nth);
        site.bots[0].fails("path_failed");
        site.bots[1].free = true;
        site.ticks(3);
        let told = site.told();
        assert_eq!(told.state, HostOrderState::Failed, "{kind}");
        assert_eq!(told.end_reason, Some(HostEndReason::TaskFailed));
        assert!(site.notes().is_empty());
    }
}

/// A robot that keeps refusing the work leaves it to another past the time its alarm takes.
/// The only one that can do it is asked on, its alarm standing.
#[test]
fn work_a_robot_keeps_refusing_goes_to_another() {
    let mut site = Site::new(PICK_AND_DROP);
    site.bots[0].refuses = Some("no way out");
    site.bots[0].at = (9.0, 0.0);
    site.ticks(3);
    site.bots[1].free = true;
    site.ticks(30);
    assert!(site.sent.is_empty(), "the nearest may take it yet");
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(site.picked_by(), [site.bots[1].id]);

    let mut site = Site::new(PICK_AND_DROP);
    site.bots.truncate(1);
    site.bots[0].refuses = Some("no way out");
    site.ticks(200);
    assert!(alarm_on(&site.core, DISPATCH_REFUSED_CODE, site.bots[0].id));
    site.bots[0].refuses = None;
    site.wait(30_000);
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
}

/// So does one that did a drive before the pickup and refuses the next.
#[test]
fn work_begun_and_then_refused_goes_to_another() {
    let steps = &[(Move, "A"), (Pick, "P-SRC"), (Drop, "P-DST")];
    let mut site = Site::new(steps);
    site.first_on_its_way();
    site.bots[0].refuses = Some("no way out");
    site.does();
    site.bots[1].free = true;
    site.ticks(80);
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(site.picked_by(), [site.bots[1].id]);
    assert_eq!(site.drives_of(site.bots[1].id), ["A", "M", "B"]);
}
