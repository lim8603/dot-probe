//! Work given out again, and what may end its order meanwhile.

use super::super::super::refused_cancels::tests::{ORDER, floor, port};
use super::super::super::tests::{declare_pallet, parts_of};
use super::super::super::{HostOrderState, UnstartedOnStop};
use super::bench::{PICK_AND_DROP, Site};
use probe_host_interface::{HostCancelKind, HostEndReason, HostPayloadLocation};

/// Broken off by the first robot, with the other yet to take it.
fn broken_off() -> Site {
    let mut site = Site::new(PICK_AND_DROP);
    site.first_on_its_way();
    site.bots[0].fails("path_failed");
    site.ticks(2);
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
    site
}

fn ended(site: &Site, state: HostOrderState, why: HostEndReason) {
    let told = site.told();
    assert_eq!(told.state, state);
    assert_eq!(told.end_reason, Some(why));
    let at = told.payload_location;
    assert!(
        matches!(at, Some(HostPayloadLocation::Origin { .. })),
        "{at:?}"
    );
}

/// The upstream withdraws it as any order: a robot was on it, so it ends in flight.
#[test]
fn the_upstream_withdraws_it() {
    for on_its_way_again in [false, true] {
        let mut site = broken_off();
        if on_its_way_again {
            site.bots[1].free = true;
            site.ticks(2);
            assert_eq!(site.sent.len(), 2);
        }
        site.host.cancel(ORDER);
        site.ticks(4);
        ended(
            &site,
            HostOrderState::Cancelled,
            HostEndReason::UpstreamCancel,
        );
        assert_eq!(site.told().cancel_kind, Some(HostCancelKind::InFlight));
        site.bots[1].free = true;
        site.ticks(4);
        assert!(site.picked_by().is_empty());
    }
}

/// Its deadline is the one it came with.
#[test]
fn its_deadline_stands() {
    let mut site = Site::new(PICK_AND_DROP);
    declare_pallet(&mut site.core, Some(3_600));
    site.first_on_its_way();
    site.core.clock.advance(3_000_000).expect("time passes");
    site.bots[0].fails("path_failed");
    site.ticks(2);
    assert_eq!(site.last_told(), Some(HostOrderState::Processing));
    site.wait(600_000);
    ended(
        &site,
        HostOrderState::DeadlineExceeded,
        HostEndReason::DeadlineExceeded,
    );
}

/// Broken off as the solution stops, it ends for that: given out again it would neither be
/// cancelled, which a stop does once, nor go out.
#[test]
fn a_stopping_fleet_ends_it() {
    for unstarted in [UnstartedOnStop::Cancel, UnstartedOnStop::Hold] {
        let mut site = Site::new(PICK_AND_DROP);
        site.first_on_its_way();
        site.core.set_unstarted_on_stop(unstarted);
        assert!(site.core.begin_stop(false).is_empty(), "it is under way");
        site.bots[0].fails("path_failed");
        site.bots[1].free = true;
        site.ticks(3);
        ended(
            &site,
            HostOrderState::Cancelled,
            HostEndReason::SolutionStop,
        );
        assert!(site.core.stop_drained());
        assert!(site.notes().is_empty());
        assert_eq!(site.sent.len(), 1);
    }
}

/// Given out again before the stop, it is work not started, and goes as that does.
#[test]
fn a_stop_after_it_takes_it_for_work_not_started() {
    let mut site = broken_off();
    site.core.set_unstarted_on_stop(UnstartedOnStop::Cancel);
    site.core.begin_stop(false);
    ended(
        &site,
        HostOrderState::Cancelled,
        HostEndReason::SolutionStop,
    );
}

/// It keeps no new layout from coming, and goes out on that, or ends where its place is gone.
#[test]
fn a_new_layout_takes_it_over() {
    for keeps_the_pickup in [true, false] {
        let mut site = broken_off();
        let mut parts = parts_of(floor(false), Vec::new());
        parts.ports = vec![port("P-DST", "B")];
        if keeps_the_pickup {
            parts.ports.push(port("P-SRC", "M"));
        }
        site.core.reserve_world(parts);
        site.bots[1].free = true;
        site.ticks(5);
        assert!(!site.core.world_reserved(), "nothing is under way");
        if keeps_the_pickup {
            let told = site.runs_to_its_end();
            assert_eq!(told.state, HostOrderState::Completed);
            assert_eq!(site.picked_by(), [site.bots[1].id]);
        } else {
            ended(&site, HostOrderState::Cancelled, HostEndReason::WorldSwap);
        }
    }
}
