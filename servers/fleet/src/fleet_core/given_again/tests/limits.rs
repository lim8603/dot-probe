//! How often work is given out again, and what is said once it is not.

use std::collections::{BTreeMap, HashSet};

use super::super::super::tests::{alarm_on, noted_of_order};
use super::super::super::{BREAKER_TRIPPED_CODE, HostOrderState, RobotFaultState};
use super::bench::{PICK_AND_DROP, Site};
use probe_fleet_interface::EMERGENCY_STOP;
use probe_host_interface::{HostEndReason, HostPayloadLocation};

/// What the alarm of the failed order says.
fn failed_with(site: &Site) -> BTreeMap<String, String> {
    let mut said = noted_of_order(&site.core, "order_failed");
    assert_eq!(said.len(), 1, "{said:?}");
    said.remove(0)
}

fn is_reported_failed(site: &Site, why: HostEndReason) {
    let told = site.told();
    assert_eq!(told.state, HostOrderState::Failed);
    assert_eq!(told.end_reason, Some(why));
    let at = told.payload_location;
    assert!(
        matches!(at, Some(HostPayloadLocation::Origin { .. })),
        "{at:?}"
    );
}

/// Two robots failing the same work is laid to the place: no third one is sent.
#[test]
fn work_two_robots_failed_is_reported() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].fault = RobotFaultState::EmergencyStop;
    site.bots[0].fails(EMERGENCY_STOP);
    site.bots[1].free = true;
    site.ticks(3);
    assert_eq!(site.sent.len(), 2);
    site.bots[1].fails("path_failed");
    site.ticks(3);
    is_reported_failed(&site, HostEndReason::TaskFailed);
    let said = failed_with(&site);
    let robots = format!("{}, {}", site.bots[0].id, site.bots[1].id);
    assert_eq!(said["robots"], robots);
    assert_eq!(said["times"], "1");
    assert_eq!(said["reason"], "task_failed");
}

/// The only robot that can do the work has it again after 30 s, then 60 s, and is not asked a
/// fourth time. So is one the order names, whoever else is free.
#[test]
fn the_only_robot_for_the_work_has_it_three_times() {
    for named in [false, true] {
        let mut site = if named {
            Site::naming_the_first(PICK_AND_DROP)
        } else {
            Site::new(PICK_AND_DROP)
        };
        if named {
            site.bots[1].free = true;
        } else {
            site.bots.truncate(1);
        }
        site.first_on_its_way();
        for (at, wait_ms) in [(1, 30_000), (2, 60_000)] {
            site.bots[0].fails("path_failed");
            site.wait(wait_ms - 2_000);
            assert_eq!(site.sent.len(), at, "{named}: not at once");
            site.wait(2_000);
            assert_eq!(site.sent.len(), at + 1, "{named}: once the time is up");
            assert_eq!(site.last_told(), Some(HostOrderState::Processing));
        }
        site.tick();
        site.bots[0].fails("path_failed");
        site.ticks(3);
        is_reported_failed(&site, HostEndReason::TaskFailed);
        let said = failed_with(&site);
        assert_eq!(said["robots"], site.bots[0].id.to_string());
        assert_eq!(said["times"], "2");
    }
}

/// The failures of work reported for its place are none of the robots', whose breakers let go
/// of them: the one the last of them trips stands under no alarm.
#[test]
fn the_failures_of_work_reported_are_forgiven() {
    let mut site = Site::new(PICK_AND_DROP);
    site.bots.truncate(1);
    let robot = site.bots[0].id;
    site.first_on_its_way();
    for wait_ms in [30_000, 60_000] {
        site.bots[0].fails("path_failed");
        site.wait(wait_ms);
        site.tick();
        assert!(site.core.take_failures_forgiven().is_empty(), "not yet");
    }
    site.bots[0].fails("path_failed");
    site.bots[0].tripped = true;
    site.tick();
    let failed: Vec<_> = site.sent.iter().map(|s| (robot, s.task)).collect();
    assert_eq!(site.core.take_failures_forgiven(), failed);
    site.bots[0].tripped = false;
    site.tick();
    assert!(noted_of_order(&site.core, BREAKER_TRIPPED_CODE).is_empty());

    // Tripped by work that is given out again, it stands under the alarm.
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].fails("path_failed");
    site.bots[0].tripped = true;
    site.tick();
    assert!(alarm_on(&site.core, BREAKER_TRIPPED_CODE, site.bots[0].id));
}

/// A robot the fleet itself stopped failed nothing: its work goes out as often as that happens.
#[test]
fn work_the_fleet_stopped_is_not_counted() {
    let mut site = Site::new(PICK_AND_DROP);
    site.bots.truncate(1);
    let robot = site.bots[0].id;
    for _ in 0..4 {
        if site.bots[0].on.is_none() {
            site.until_on("navigate");
        }
        let all = HashSet::from([robot]);
        site.core.keep_stopped(all.clone(), all, false);
        site.bots[0].fault = RobotFaultState::EmergencyStop;
        site.bots[0].fails(EMERGENCY_STOP);
        site.ticks(3);
        assert_eq!(site.last_told(), Some(HostOrderState::Processing));
        site.core
            .keep_stopped(HashSet::new(), HashSet::new(), false);
        site.bots[0].fault = RobotFaultState::None;
        site.ticks(2);
        assert!(site.bots[0].on.is_some(), "at once");
    }
    let told = site.runs_to_its_end();
    assert_eq!(told.state, HostOrderState::Completed);
}

/// Another robot that has no way to the pickup is no other one to do the work.
#[test]
fn a_robot_with_no_way_there_does_not_keep_the_work_from_the_one_that_failed() {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[1].free = true;
    let off = [("link", "MB~r", false)];
    site.core
        .set_overrides(crate::overrides::Overrides::from_wire(off));
    site.bots[0].fails("path_failed");
    site.ticks(3);
    assert_eq!(site.sent.len(), 1);
    site.wait(30_000);
    let last = site.sent.last().expect("sent");
    assert_eq!((last.robot, site.sent.len()), (site.bots[0].id, 2));
}
