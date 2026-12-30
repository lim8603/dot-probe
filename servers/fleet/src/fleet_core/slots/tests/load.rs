//! What a robot of two slots is told it carries as it is sent out.

use probe_fleet_interface::AboardPayload;

use super::stands::{begins, fails};
use super::*;
use crate::payload_hold::PayloadFound;
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};

/// A payload in `slot`, of a type its order does not name.
fn one_in(slot: &str) -> AboardPayload {
    AboardPayload::new(None, Some(slot.to_owned()))
}

/// What each task of the type `kind` was told is aboard.
fn loads(sent: &[DispatchIntent], kind: &str) -> Vec<LoadAboard> {
    let its = sent.iter().filter(|d| d.spec.task_type == kind);
    its.map(|d| d.spec.load.clone()).collect()
}

/// The payload an order before left in A1 is told of with every task of the next, carried
/// through A2: as it is fetched, beside its own, and once that was put down and the equipment
/// said so. Told of the one alone, the robot would drive by the weight of that.
#[test]
fn every_task_tells_of_all_that_is_aboard() {
    let mut site = Site::new();
    site.signalled = true;
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    let left = site.core.slots_left.get_mut(&site.robot).expect("kept");
    left.get_mut("A1").expect("in A1").payload_type = Some("roll".to_owned());
    let (sent, _) = site.runs(
        "TWO",
        vec![(Pick, "M"), (Drop, "B"), (Move, "A")],
        "A2",
        None,
    );
    let roll = AboardPayload::new(Some("roll".to_owned()), Some("A1".to_owned()));
    let (one, both) = (vec![roll.clone()], vec![roll, one_in("A2")]);
    let beside = |payloads| LoadAboard::of_slots(payloads, vec!["A2".to_owned()]);
    assert_eq!(
        loads(&sent, "pick"),
        [beside(one.clone())],
        "A2 has no word"
    );
    assert_eq!(loads(&sent, "drop"), [LoadAboard::Laden(both.clone())]);
    let drives = loads(&sent, "navigate");
    assert_eq!(drives.last(), Some(&LoadAboard::Laden(one)), "{drives:?}");
    assert!(drives.contains(&LoadAboard::Laden(both)), "{drives:?}");
}

/// A person who has a stopped pick made again says where that payload is, and nothing of the
/// other: a robot with no sensor comes out of the dock by that word alone.
#[test]
fn a_word_on_one_payload_leaves_the_other_aboard() {
    let mut site = Site::new();
    let (laden, _) = begins(&mut site, "LADEN", "A2", "drop", false);
    let (picks, pick) = begins(&mut site, "PICKS", "A1", "pick", true);
    let (during, unknown) = (TransferPhase::During, PayloadHolder::Unknown);
    fails(&mut site, pick, during, unknown);
    site.tick();
    let inputs = [site.input()];
    let found = Some(PayloadFound::AtEquipment);
    let said = site.core.resume_from(picks.as_uuid(), found, &inputs);
    assert_eq!(said, Ok(site.robot));
    let sent = site.tick();
    let load = loads(&sent, "pick");
    assert_eq!(
        load,
        [LoadAboard::Laden(vec![one_in("A2")])],
        "{laden} beside it"
    );
}

/// A move of the fleet's own is of no order, and is told of the payloads of all of them.
#[test]
fn a_move_of_the_fleets_own_tells_of_every_payload() {
    let mut site = Site::new();
    begins(&mut site, "ONE", "A1", "drop", false);
    begins(&mut site, "TWO", "A2", "drop", false);
    let load = site.core.load_at_start(site.robot, Uuid::new_v4());
    assert_eq!(load, LoadAboard::Laden(vec![one_in("A1"), one_in("A2")]));
}

/// A payload nobody can put in a slot is told of beside those they can.
#[test]
fn a_payload_in_no_known_slot_is_told_of_too() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.core.laden.insert(site.robot);
    let load = site.core.load_at_start(site.robot, Uuid::new_v4());
    let LoadAboard::PartlyKnown(load) = load else {
        panic!("{load:?}")
    };
    assert_eq!(
        load.payloads(),
        [one_in("A1"), AboardPayload::new(None, None)]
    );
    assert_eq!(load.unknown_slots(), ["A2"]);
}
