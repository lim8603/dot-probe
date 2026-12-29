//! What a person says of one slot of a robot, beside what the others hold.

use super::*;
use crate::fleet_core::PayloadBusy;
use crate::payload_hold::{EndReason, HeldOutcome};

/// A slot said to be empty or laden is that slot alone: what the fleet remembers of the other
/// stays, and so does the payload aboard the robot.
#[test]
fn a_word_on_one_slot_leaves_the_other() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    assert_eq!(site.judged(), [Present, Unknown]);

    let said = site.core.settle_slot(site.robot, "A2", false);
    assert_eq!(said, Ok(vec![mark("A2", false)]));
    assert_eq!(site.judged(), [Present, Absent]);
    assert!(site.core.remembers_payload(site.robot));

    let said = site.core.settle_slot(site.robot, "A2", true);
    assert_eq!(said, Ok(vec![mark("A2", true)]));
    let said = site.core.settle_slot(site.robot, "A1", false);
    assert_eq!(said, Ok(vec![mark("A1", false)]));
    assert_eq!(site.judged(), [Absent, Present]);
}

/// A payload aboard in no slot anyone could name is the one a person finds in a slot, with its
/// identifier; a slot that has one already keeps that, and the other stays aboard somewhere.
#[test]
fn a_payload_in_no_known_slot_is_the_one_a_person_finds() {
    for known in [false, true] {
        let mut site = Site::new();
        if known {
            site.runs("ONE", vec![(Pick, "M")], "A1", None);
        }
        site.tick();
        site.core.laden.insert(site.robot);
        site.core.aboard_ids.insert(site.robot, "P-9".to_owned());
        assert!(site.core.remembers_in_no_slot(site.robot));
        site.core
            .settle_slot(site.robot, "A1", true)
            .expect("no work there");
        assert_eq!(site.judged(), [Present, Unknown], "{known}");
        assert_eq!(site.core.remembers_in_no_slot(site.robot), known);
        let id = site.core.id_aboard(site.robot, Some("A1")).cloned();
        assert_eq!(id, (!known).then(|| "P-9".to_owned()));
    }
}

/// While work has its payload in one slot, held or under way, that slot is settled with the
/// work, and the other by itself.
#[test]
fn a_slot_is_settled_beside_work_that_has_its_payload_in_another() {
    for held in [false, true] {
        let mut site = Site::new();
        let steps = vec![(Pick, "M"), (Drop, "B")];
        let (sent, _) = site.runs("ONE", steps, "A1", Some("drop"));
        let drop = sent.last().expect("the drop").task_uuid;
        site.core.confirm_dispatch(drop, site.robot);
        let mission = site.core.mission_of_task(drop).expect("its mission");
        assert_eq!(
            site.core.slot_of_mission(mission.as_uuid()).as_deref(),
            Some("A1")
        );
        let busy = if held {
            let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
            site.core.try_hold(mission, cause, outcome).expect("held");
            let rows = site.core.held_missions();
            assert_eq!(rows[0].slot.as_deref(), Some("A1"));
            PayloadBusy::Held
        } else {
            PayloadBusy::UnderWay
        };
        for aboard in [false, true] {
            let said = site.core.settle_slot(site.robot, "A1", aboard);
            assert_eq!(said, Err(busy), "{aboard}");
        }
        let said = site.core.settle_slot(site.robot, "A2", false);
        assert_eq!(said, Ok(vec![mark("A2", false)]));
        // Of the whole robot nothing is said while it has work, as before.
        assert_eq!(site.core.settle_payload(site.robot, false), Err(busy));
        assert_eq!(site.judged()[1], Absent);
    }
}

/// A robot has the slots its model names, and one of one slot has none to speak of.
#[test]
fn a_robot_has_the_slots_it_works_by() {
    let mut site = Site::new();
    site.tick();
    assert!(site.core.has_slot(site.robot, "A2"));
    assert!(!site.core.has_slot(site.robot, "A3"));
    site.rolled_back = true;
    site.tick();
    assert!(!site.core.has_slot(site.robot, "A2"));
}
