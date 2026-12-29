//! Who counts as another robot that can do the work, and what is said while nobody does it.

use std::collections::HashSet;

use super::super::super::refused_cancels::tests::ORDER;
use super::super::super::{
    DEFAULT_CLAIM_WINDOW_MS, GiveWayTo, HostOrderState, RobotFaultState, SitePolicy,
};
use super::bench::{PICK_AND_DROP, Site};
use probe_fleet_interface::{AlarmGrade, AlarmRecovery, EMERGENCY_STOP, ReportedAlarm};
use probe_host_interface::HostStepKind::{Drop, Pick, WorkInstruction};
use probe_host_interface::{
    HostEndReason, HostOrder, HostOrderStep, HostPayloadLocation, OrderIntent,
};

/// The other robot stands loaded by an order that ended, and nothing says when it puts that
/// down: it is no other robot for the work. Given its drop, it is one again.
#[test]
fn a_robot_that_waits_with_a_payload_is_no_other_robot_for_the_work() {
    for has_its_drop in [false, true] {
        let mut site = Site::new(PICK_AND_DROP);
        site.first_on_its_way();
        site.bots[1].free = true;
        site.core.laden.insert(site.bots[1].id);
        if has_its_drop {
            let intent = OrderIntent::Move {
                destination: "A".to_owned(),
                robot: Some("R-2".to_owned()),
            };
            let steps = vec![HostOrderStep::new(Drop, "A")];
            let drop = HostOrder::from_intent("MES-DROP", intent);
            site.host.submit(drop.with_steps(steps));
            site.ticks(2);
        }
        site.bots[0].fails("path_failed");
        site.wait(30_000);
        let own = site.sent.iter().filter(|s| s.robot == site.bots[0].id);
        let times = if has_its_drop { 1 } else { 2 };
        assert_eq!(own.count(), times, "has its drop: {has_its_drop}");
    }
}

/// A robot at other work under an alarm that has it take none is no other robot for this one: what
/// it does ends by itself, and its alarm does not. An alarm that keeps no work from it is no such.
#[test]
fn a_robot_whose_alarm_refuses_work_is_no_other_robot_for_the_work() {
    for (grade, times) in [(AlarmGrade::Danger, 2), (AlarmGrade::Warning, 1)] {
        let mut site = Site::new(PICK_AND_DROP);
        site.first_on_its_way();
        assert!(site.bots[1].on.is_some(), "at other work");
        site.bots[1].alarms = vec![ReportedAlarm {
            code: "LIFT_STUCK".to_owned(),
            grade,
            message: String::new(),
            recovery: AlarmRecovery::default(),
            blocks_work: None,
            category: None,
            params: std::collections::BTreeMap::new(),
        }];
        site.bots[0].fails("path_failed");
        site.wait(30_000);
        let own = site.sent.iter().filter(|s| s.robot == site.bots[0].id);
        assert_eq!(own.count(), times, "{grade:?}");
    }
}

/// `R-1` at M, on its way to a pickup at W that `R-2` comes to over M only, and nowhere for
/// an idle robot to go.
fn at_the_neck() -> Site {
    let mut site = Site::new(&[(Pick, "W"), (Drop, "P-DST")]);
    site.core.set_site_policy(SitePolicy {
        give_way_to: GiveWayTo::WaitNode,
        ..SitePolicy::default()
    });
    site.bots[0].at = (10.0, 0.0);
    site.first_on_its_way();
    site
}

/// The robot that failed stands where the other must pass, with nowhere to go. It is the only
/// one that can do the work then, and has it once it has waited.
#[test]
fn the_robot_that_failed_does_the_work_the_other_cannot_pass_it_for() {
    let mut site = at_the_neck();
    site.bots[0].fails("path_failed");
    site.ticks(20);
    site.bots[1].free = true;
    site.wait(30_000);
    site.wait(10_000);
    let last = site.sent.last().expect("sent");
    assert_eq!((last.robot, site.sent.len()), (site.bots[0].id, 2));
}

/// A robot the fleet stopped did not fail: let go on with the others, it goes on with its own
/// work, the nearest to it.
#[test]
fn a_robot_the_fleet_stopped_keeps_its_place_in_the_work() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].at = (9.0, 0.0);
    let all: HashSet<_> = site.bots.iter().map(|b| b.id).collect();
    site.core.keep_stopped(all.clone(), all, false);
    site.bots[0].fault = RobotFaultState::EmergencyStop;
    site.bots[1].fault = RobotFaultState::EmergencyStop;
    site.bots[0].fails(EMERGENCY_STOP);
    site.bots[1].free = true;
    site.ticks(5);
    assert_eq!(site.bound(), None, "nor does it have it by naming it");
    site.core
        .keep_stopped(HashSet::new(), HashSet::new(), false);
    site.bots[0].fault = RobotFaultState::None;
    site.bots[1].fault = RobotFaultState::None;
    site.ticks(2);
    let last = site.sent.last().expect("sent");
    assert_eq!((last.robot, site.sent.len()), (site.bots[0].id, 2));
}

/// Work given out again three times stands under an alarm that names its robot and why, and
/// the order stays open. It lets go once the work gets on.
#[test]
fn work_that_keeps_breaking_off_stands_under_an_alarm() {
    let code = "order_keeps_breaking_off";
    let mut site = Site::new(PICK_AND_DROP);
    site.bots.truncate(1);
    site.bots[0].full_fidelity = true;
    site.until_on("navigate");
    for (times, wait_ms) in [(1, 30_000), (2, 60_000), (3, 120_000), (4, 240_000)] {
        site.bots[0].on = None;
        site.wait(DEFAULT_CLAIM_WINDOW_MS);
        assert_eq!(site.notes().len(), times);
        let sent = site.sent.len();
        site.wait(wait_ms - 5_000);
        assert_eq!(site.sent.len(), sent, "{times}: it waits first");
        site.wait(5_000);
        assert_eq!(site.sent.len(), sent + 1, "{times}");
        assert_eq!(site.last_told(), Some(HostOrderState::Processing));
        let alarm = site.alarm(code);
        assert_eq!(alarm.is_some(), times >= 3, "{times}");
        if let Some(alarm) = alarm {
            assert_eq!(alarm.params["order"], ORDER);
            assert_eq!(alarm.params["times"], times.to_string());
            assert_eq!(alarm.params["robot"], site.bots[0].id.to_string());
            assert_eq!(alarm.params["reason"], "restored_unclaimed");
        }
    }
    site.does();
    site.ticks(2);
    assert!(site.alarm(code).is_none());
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
}

/// An order whose robot people took off the roster waits for it, and says so.
#[test]
fn an_order_that_waits_for_a_robot_off_the_roster_says_so() {
    let code = "order_robot_absent";
    let mut site = Site::naming_the_first(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].silent = true;
    site.wait(300_000);
    assert!(site.alarm(code).is_none());
    site.core.robot_taken_off(site.bots[0].id, 0);
    site.wait(DEFAULT_CLAIM_WINDOW_MS);
    let alarm = site.alarm(code).expect("it stands");
    assert_eq!(alarm.params["robot"], site.bots[0].id.to_string());
    // Nor is the next run of the fleet told of that robot.
    site.restarts();
    site.bots.remove(0);
    site.wait(DEFAULT_CLAIM_WINDOW_MS);
    site.wait(DEFAULT_CLAIM_WINDOW_MS);
    assert!(site.alarm(code).is_some());
    site.host.cancel(ORDER);
    site.ticks(10);
    assert_eq!(site.last_told(), Some(HostOrderState::Cancelled));
    assert!(site.alarm(code).is_none());
}

/// Work of a robot off the roster that may not be given again is not left open: it is
/// reported, or held where people may have loaded the robot meanwhile.
#[test]
fn work_of_a_robot_off_the_roster_that_cannot_go_again_does_not_stay_open() {
    let steps = &[(WorkInstruction, "P-DST"), (Pick, "P-SRC"), (Drop, "P-DST")];
    for (kind, nth) in [("work_instruction", 1), ("navigate", 2)] {
        let mut site = Site::new(steps);
        site.until_nth(kind, nth);
        site.bots[0].silent = true;
        site.core.robot_taken_off(site.bots[0].id, 0);
        site.ticks(3);
        let told = site.told();
        assert_eq!(told.state, HostOrderState::Failed, "{kind}");
        assert_eq!(told.end_reason, Some(HostEndReason::RestoredUnclaimed));
        let at = told.payload_location;
        assert!(matches!(at, Some(HostPayloadLocation::Origin { .. })));
    }
    let mut site = Site::new(&[]);
    site.first_on_its_way();
    site.bots[0].silent = true;
    site.core.robot_taken_off(site.bots[0].id, 0);
    site.ticks(3);
    assert_eq!(site.core.held().len(), 1, "people may have loaded it");
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
}
