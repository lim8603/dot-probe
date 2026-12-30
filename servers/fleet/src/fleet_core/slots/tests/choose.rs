//! Which robots of several slots work goes to: those with one slot that does for all of it.

use std::collections::{BTreeMap, BTreeSet};

use probe_fleet_interface::{AnnouncedDrive, Kinematics};

use super::super::super::tests::core_at_dock;
use super::*;
use crate::payload_fit::DeclaredPayload;

const LEFT: i32 = 1_571;
const RIGHT: i32 = -1_571;

/// A model's slot that takes `accepts` in through `faces`.
fn slot(id: &str, accepts: &[&str], faces: &[i32]) -> DeclaredSlot {
    DeclaredSlot {
        id: id.to_owned(),
        enabled: true,
        body_offset: None,
        transfer_mrad: faces.to_vec(),
        accepts: accepts.iter().map(|name| (*name).to_owned()).collect(),
    }
}

/// The site with a dock its robot, a mecanum one, drives into forwards, on a floor of rolls and boxes, and
/// the robot's model with `slots`.
fn site_with(slots: Vec<DeclaredSlot>) -> (FleetCore, RobotInput) {
    let mut site = Site::new();
    site.core = core_at_dock();
    let types = ["roll", "box"].map(|name| (name.to_owned(), DeclaredPayload::default()));
    let carrier = Carrier {
        accepts: Some(BTreeSet::from(["roll".to_owned(), "box".to_owned()])),
        slots,
        ..Carrier::default()
    };
    site.core.set_payload_facts(PayloadFacts {
        declared: Some(BTreeMap::from(types)),
        carriers: HashMap::from([(site.robot, carrier)]),
    });
    let mut input = site.input();
    let announce = input.handover.announce.as_mut().expect("announced");
    announce.drive = Some(AnnouncedDrive {
        follows_curves: false,
        joins_links: false,
        stops_on_links: false,
        takes_speed_caps: true,
        kinematics: Kinematics::Mecanum,
        transfer_sides_mrad: vec![0, LEFT, RIGHT],
        depart_mrad: 87,
    });
    site.core.judge_readiness(std::slice::from_ref(&input));
    (site.core, input)
}

/// That one slot takes the payload and another faces the dock does not make a robot that can
/// carry it there.
#[test]
fn one_slot_does_for_the_payload_and_the_dock() {
    let front = &[0][..];
    for (slots, can) in [
        (
            [slot("A1", &["roll"], &[]), slot("A2", &["box"], &[])],
            true,
        ),
        (
            [slot("A1", &["roll"], front), slot("A2", &["box"], &[LEFT])],
            true,
        ),
        (
            [slot("A1", &["roll"], &[LEFT]), slot("A2", &["box"], front)],
            false,
        ),
        (
            [slot("A1", &["box"], front), slot("A2", &["box"], front)],
            false,
        ),
        (
            [slot("A1", &[], front), slot("A2", &["box"], &[LEFT])],
            true,
        ),
    ] {
        let (core, input) = site_with(slots.to_vec());
        let world = core.world.as_ref().expect("a world");
        let docks = [world.dock_at("D").expect("a dock").1];
        let does = |payload, takes_in| core.has_a_slot_for(&input, payload, &docks, takes_in);
        assert_eq!(does(Some("roll"), true), can, "{slots:?}");
        assert!(does(None, true), "some slot faces the dock: {slots:?}");
    }
}

/// A slot switched off takes nothing in and lets out what it has. A robot of one slot is judged
/// as it was, by the whole of its model.
#[test]
fn a_slot_switched_off_only_lets_out() {
    let mut off = slot("A1", &[], &[]);
    off.enabled = false;
    let (core, mut input) = site_with(vec![off, slot("A2", &["box"], &[])]);
    assert!(!core.has_a_slot_for(&input, Some("roll"), &[], true));
    assert!(core.has_a_slot_for(&input, Some("roll"), &[], false));

    let announce = input.handover.announce.as_mut().expect("announced");
    announce.software_features.clear();
    let mut core = core;
    core.judge_readiness(std::slice::from_ref(&input));
    assert!(core.has_a_slot_for(&input, Some("roll"), &[], true));
}

/// An order no slot of any robot does for is refused as it comes in, where it would have waited
/// for good, bound to a robot that refuses it.
#[test]
fn an_order_no_one_slot_does_for_is_refused() {
    use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep, HostSystem};

    let front = &[0][..];
    for (roll, can) in [(front, true), (&[LEFT][..], false)] {
        let slots = vec![slot("A1", &["roll"], roll), slot("A2", &["box"], front)];
        let (mut core, input) = site_with(slots);
        let host = QueuedHost::new("mes", HostSystem::Mes);
        core.set_host(Box::new(host.clone()));
        let order = HostOrder::new("MES-1", "P-DOCK", "A", "roll");
        let steps = vec![
            HostOrderStep::new(Pick, "P-DOCK"),
            HostOrderStep::new(Drop, "A"),
        ];
        host.submit(order.with_steps(steps));
        core.begin_tick(std::slice::from_ref(&input));
        core.finish_tick();
        let said = host.status_of("MES-1").expect("answered");
        assert_eq!(said.state != HostOrderState::Rejected, can, "{said:?}");
    }
}
