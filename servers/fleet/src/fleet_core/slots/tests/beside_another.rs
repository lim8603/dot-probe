//! Work of one slot refused, withdrawn or broken off while another slot holds a payload that an
//! earlier order left.

use probe_fleet_interface::equipment::dock_refusal::NOTHING_TO_HAND_OVER;
use probe_host_interface::{HostOrder, HostOrderStep, HostSystem, OrderIntent};

use super::super::super::REFUSAL_ALARM_AFTER_MS;
use super::super::super::tests::order_state;
use super::*;
use crate::order::OrderState;

/// A site whose robot has a payload an earlier order left in A1, which its sensor reads.
fn laden_in_a1() -> Site {
    let mut site = Site::new();
    site.runs("LEFT", vec![(Pick, "M")], "A1", None);
    site.reads = vec![("A1", Some(true)), ("A2", None)];
    site
}

/// Has the sensor of A2 read `load` from now on.
fn reads_in_a2(site: &mut Site, load: Option<bool>) {
    site.reads = vec![("A1", Some(true)), ("A2", load)];
    site.tick();
}

/// A robot that has nothing to put down from its slot is a person's matter as soon as the
/// sensor of that slot bears it out: what another holds is nothing against that.
#[test]
fn a_drop_refused_for_an_empty_slot_is_held_by_the_sensor_of_that_slot() {
    for (read, is_held) in [(Some(false), true), (Some(true), false)] {
        let mut site = laden_in_a1();
        let steps = vec![(Pick, "M"), (Drop, "B")];
        let (sent, _) = site.runs("TWO", steps, "A2", Some("drop"));
        let drop = sent.last().expect("the drop").task_uuid;
        site.core
            .refuse_dispatch(drop, site.robot, NOTHING_TO_HAND_OVER);
        let refusal = site.core.refusals.get_mut(&drop).expect("refused");
        refusal.last_ms = refusal.reason_since_ms + REFUSAL_ALARM_AFTER_MS;
        reads_in_a2(&mut site, read);
        let mission = site.core.mission_of_task(drop).expect("its mission");
        assert_eq!(site.core.held().contains_key(&mission), is_held, "{read:?}");
    }
}

/// An order withdrawn while nobody knows whether its payload is aboard is over once the sensor
/// of its slot reads empty.
#[test]
fn a_withdrawn_order_ends_once_its_own_slot_reads_empty() {
    for (read, ends) in [(Some(false), true), (None, false), (Some(true), false)] {
        let mut site = laden_in_a1();
        holds_when_withdrawn(&mut site.core);
        let steps = vec![(Pick, "M"), (Drop, "B")];
        let (sent, host) = site.runs("TWO", steps, "A2", Some("drop"));
        let drop = sent.last().expect("the drop").task_uuid;
        site.core.confirm_dispatch(drop, site.robot);
        host.cancel("TWO");
        site.tick();
        assert_eq!(site.core.held().len(), 1, "in the middle of a drop");
        // Held for the first cancel, it is not wanted any more by the next.
        host.cancel("TWO");
        for _ in 0..3 {
            reads_in_a2(&mut site, read);
        }
        assert_eq!(site.core.held().is_empty(), ends, "{read:?}");
        assert_eq!(site.judged()[0], Present, "what A1 holds stays");
    }
}

/// Work whose drive to its pick failed is given out again with a payload of earlier work in
/// another slot: its own still stands at the pickup. Read in a slot nothing accounts for, there
/// may be one of it aboard.
#[test]
fn work_is_given_again_beside_a_payload_left_in_another_slot() {
    for (read, again) in [(None, true), (Some(false), true), (Some(true), false)] {
        let mut site = laden_in_a1();
        let steps = vec![(Pick, "M"), (Drop, "B")];
        let (sent, _) = site.runs("TWO", steps, "A2", Some("navigate"));
        let (robot_id, task_id) = (site.robot, sent.last().expect("the drive").task_uuid);
        let mission = site.core.mission_of_task(task_id).expect("its mission");
        site.core.confirm_dispatch(task_id, robot_id);
        reads_in_a2(&mut site, read);
        site.pending = vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id,
            task_id,
            error: "blocked".into(),
            handshake: None,
            attempt: 0,
        }];
        site.tick();
        assert_eq!(
            site.core.given_again.contains_key(&mission),
            again,
            "{read:?}"
        );
        let state = order_state(&site.core, "TWO");
        assert_eq!(state != OrderState::Failed, again, "{read:?}: {state:?}");
    }
}

/// An order to put down a payload its robot has not got may be withdrawn, where each slot is
/// empty or holds one known to be another.
#[test]
fn an_order_for_a_payload_not_aboard_is_withdrawn_beside_another() {
    let cases = [
        (Some("P-1"), Some(false), true),
        // It may be in A2, or be the one nobody named in A1.
        (Some("P-1"), None, false),
        (None, Some(false), false),
        (Some("P-2"), Some(false), false),
    ];
    for (left, read, not_aboard) in cases {
        let mut site = laden_in_a1();
        let kept = site.core.slots_left.get_mut(&site.robot).expect("kept");
        kept.get_mut("A1").expect("the slot").payload_id = left.map(str::to_owned);
        reads_in_a2(&mut site, read);
        site.unfit = true;
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        site.core.set_host(Box::new(host.clone()));
        let robot = Some("R-1".to_owned());
        let destination = "B".to_owned();
        let intent = OrderIntent::Move { destination, robot };
        let mut order = HostOrder::from_intent("OFF", intent);
        order.steps = vec![HostOrderStep::new(Drop, "B")];
        order.payload_id = Some("P-2".to_owned());
        host.submit(order);
        site.tick();
        host.cancel("OFF");
        site.tick();
        let state = order_state(&site.core, "OFF");
        let case = format!("A1 = {left:?}, A2 read {read:?}: {state:?}");
        assert_eq!(state == OrderState::Cancelled, not_aboard, "{case}");
        assert_eq!(site.judged()[0], Present, "{case}");
    }
}
