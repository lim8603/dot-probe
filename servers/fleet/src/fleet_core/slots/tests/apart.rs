//! What the fleet remembers of each slot of a robot against what the slot's sensor reads.

use super::*;
use crate::fleet_core::PAYLOAD_MISMATCH_CODE;

/// The variant and the slot the alarm of a payload gone or come unasked tells of, where it
/// stands.
fn told_apart(site: &Site) -> Option<(String, Option<String>)> {
    let alarm = standing(&site.core, PAYLOAD_MISMATCH_CODE, site.robot)?;
    let param = |name: &str| alarm.params.get(name).cloned();
    Some((param("variant").expect("which way"), param("slot")))
}

fn of(variant: &str, slot: &str) -> (String, Option<String>) {
    (variant.to_owned(), Some(slot.to_owned()))
}

/// A payload people took out of one slot is told of though the robot as a whole reads laden by
/// another, and so is one they put in; a person's word on that slot settles it.
#[test]
fn a_slot_that_reads_otherwise_is_told_of_beside_a_laden_one() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.runs("TWO", vec![(Pick, "M")], "A2", None);
    let laden = Some(true);
    site.reads = vec![("A1", laden), ("A2", laden)];
    site.tick();
    assert_eq!(told_apart(&site), None);

    site.reads = vec![("A1", Some(false)), ("A2", laden)];
    site.tick();
    assert_eq!(told_apart(&site), Some(of("missing", "A1")));
    site.core
        .settle_slot(site.robot, "A1", false)
        .expect("no work there");
    site.tick();
    assert_eq!(told_apart(&site), None);

    site.reads = vec![("A1", laden), ("A2", laden)];
    site.tick();
    assert_eq!(told_apart(&site), Some(of("unexpected", "A1")));
}

/// A slot that work uses reads otherwise for a moment by design, one without a sensor says
/// nothing, and one that reads loaded may hold the payload nobody has put in a slot.
#[test]
fn a_slot_in_use_or_unread_is_not_told_of() {
    let mut site = Site::new();
    site.runs("LEFT", vec![(Pick, "M")], "A2", None);
    let steps = vec![(Pick, "M"), (Drop, "B")];
    let (sent, _) = site.runs("ONE", steps, "A1", Some("drop"));
    let drop = sent.last().expect("the drop").task_uuid;
    site.core.confirm_dispatch(drop, site.robot);
    for read in [Some(true), Some(false), None] {
        site.reads = vec![("A1", read), ("A2", Some(true))];
        site.tick();
        assert_eq!(told_apart(&site), None, "{read:?}");
    }

    let mut site = Site::new();
    site.tick();
    site.core.settle_payload(site.robot, true).expect("idle");
    site.reads = vec![("A1", Some(true)), ("A2", Some(false))];
    site.tick();
    assert_eq!(told_apart(&site), None, "it is the one in no known slot");
}
