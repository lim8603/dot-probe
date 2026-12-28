use super::super::tests::{announcing, door_world, input};
use super::super::{CONTRACT_VERSION, Reach, Uuid};
use super::*;
use probe_fleet_interface::capability;

/// A robot reads the doors on its route when it speaks the contract; one that
/// speaks another, or has not announced itself, reads none.
#[test]
fn a_robot_passes_doors_when_it_speaks_the_contract() {
    let mut robot = input(Uuid::new_v4(), 0.0, 0.0, true);
    robot.capabilities.add(capability::PIO_RF);
    assert!(Reach::of(&robot).door_pios.is_empty(), "not announced");
    let mut robot = announcing(robot, "b1");
    robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
    robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION - 1;
    assert!(
        Reach::of(&robot).door_pios.is_empty(),
        "another contract, the module announced fitted"
    );
    robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;
    robot
        .handover
        .announce
        .as_mut()
        .unwrap()
        .capabilities
        .clear();
    assert!(
        Reach::of(&robot).door_pios.is_empty(),
        "the module on its roster, not announced fitted"
    );
    robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
    assert_eq!(Reach::of(&robot).door_pios, vec![capability::PIO_RF]);
}

/// A release never ends between the node in front of a door and the node
/// past it: it is pulled back to the node in front.
#[test]
fn a_release_never_ends_inside_a_door_pass() {
    let world = door_world("RF");
    let route: Vec<String> = ["A", "D1", "D2", "B"].map(str::to_owned).to_vec();
    assert_eq!(door_spans(&route, &world.door_passes(&route)), [(1, 2)]);
    let back_over: Vec<String> = ["D1", "A", "D1", "D2", "B"].map(str::to_owned).to_vec();
    assert_eq!(
        door_spans(&back_over, &world.door_passes(&back_over)),
        [(2, 3)],
        "the pass, not the door node met first"
    );
    let spans = [(2, 4)];
    assert_eq!(keep_out_of_doors(3, &spans), 2, "inside");
    assert_eq!(keep_out_of_doors(2, &spans), 2, "in front");
    assert_eq!(keep_out_of_doors(4, &spans), 4, "past");
    assert_eq!(keep_out_of_doors(1, &spans), 1);
}
