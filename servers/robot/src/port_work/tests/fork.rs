//! A robot that works ports with the fork on its lift, through a dock the layout
//! draws: the lift's heights against the port's load surface, the wait for the
//! lift at the entry node, a lift short of its height, and the refusals before
//! anything moves.

use std::sync::atomic::Ordering;

use probe_fleet_interface::equipment::{
    ContactOffset, EquipmentStep, HandshakeCause, TransferDirection,
};

use super::super::{DockingModel, Fork, NO_OFFSET, OUT_OF_REACH, Place, PortWork};
use super::{CONTACT, DOCK, SimLift, SimRobot, drawn_dock, port, seeded_bodies, step};

/// The port's load surface above the floor at its contact node, in mm.
const SURFACE_MM: i32 = 1_200;
const FORK: Fork = Fork {
    lowered_mm: 100,
    raised_mm: 1_600,
    under_mm: 30,
    over_mm: 50,
    tolerance_mm: 4,
    leave_within_mm: None,
    wait_ms: 2_000,
};
/// The lift height a pick comes in at and a drop sets down to.
const UNDER: i32 = SURFACE_MM - 30 - 100;
/// The lift height a drop comes in at and a pick lifts to.
const OVER: i32 = SURFACE_MM + 50 - 100;

/// A robot with `fork` on a lift that moves `rate_mm` a cycle, at the entry node of
/// [`drawn_dock`].
fn forked(spec: &super::PortSpec, loaded: bool, fork: Fork, rate_mm: i32) -> SimRobot {
    let mut robot = SimRobot::new(spec, loaded);
    robot.place = Some(Place::Dock(drawn_dock()));
    robot.model = DockingModel {
        fork: Some(fork),
        ..DockingModel::default()
    };
    robot.lift = Some(SimLift {
        mm: 0,
        target: 0,
        rate_mm,
        stalls_at: None,
        transfer: false,
    });
    robot
}

fn fork_step(spec: &super::PortSpec, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        contact_offset: Some(ContactOffset {
            x_mm: 0,
            y_mm: 0,
            z_mm: SURFACE_MM,
        }),
        ..step(spec, direction, 0)
    }
}

#[test]
fn a_pick_comes_in_under_the_load_surface_and_lifts_the_payload_over_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(&spec, false, FORK, 2_000);

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    assert_eq!(result, Ok(()));
    assert!(!faulted);
    assert_eq!(robot.lift_orders, [UNDER, OVER]);
    assert!(robot.loaded);
    assert!(!robot.material.load(Ordering::Acquire));
    assert_eq!(robot.pose, CONTACT, "back on the entry node");
    assert!(
        robot.held_at.is_empty(),
        "a lift that keeps up holds nothing"
    );
    assert!(!robot.lift_short);
}

#[test]
fn a_drop_comes_in_over_the_load_surface_and_sets_the_payload_down_under_it() {
    let [_, _, both] = seeded_bodies();
    let spec = port(both, false);
    let mut robot = forked(&spec, true, FORK, 2_000);

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Deliver));

    assert_eq!(result, Ok(()));
    assert_eq!(robot.lift_orders, [OVER, UNDER]);
    assert!(!robot.loaded);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn a_lift_short_of_its_height_near_the_contact_node_stops_the_robot_there_under_its_alarm() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    // The way in takes 15 cycles, the lift some 27.
    let mut robot = forked(&spec, false, FORK, 40);
    robot.glides = true;
    robot.path_cycles = 15;

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight));
    assert!(robot.lift_short, "the alarm is raised");
    assert!(!faulted, "nothing moved the payload");
    assert!(robot.held_at.is_empty(), "no wait on the way in");
    assert!(
        robot.cancelled_at_end,
        "the path stops where the robot stands"
    );
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
    let off = (DOCK.x - robot.pose.x).hypot(robot.pose.y);
    assert!(
        off > 0.0 && off <= 0.2 + 1e-9,
        "stopped within the contact node's arrival radius, short of it: {:?}",
        robot.pose
    );
}

#[test]
fn the_robot_leaves_the_entry_node_only_with_the_lift_as_close_as_the_model_says() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(
        &spec,
        false,
        Fork {
            leave_within_mm: Some(0),
            ..FORK
        },
        100,
    );
    robot.glides = true;
    robot.path_cycles = 15;

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    assert_eq!(result, Ok(()));
    assert!(!robot.held_at.is_empty(), "held for the lift");
    assert!(
        robot.held_at.iter().all(|at| *at == CONTACT),
        "held on the entry node only: {:?}",
        robot.held_at
    );
}

#[test]
fn a_lift_not_close_enough_by_the_end_of_the_wait_stops_the_robot_at_the_entry_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(
        &spec,
        false,
        Fork {
            leave_within_mm: Some(0),
            ..FORK
        },
        40,
    );
    robot.lift.as_mut().unwrap().stalls_at = Some(500);

    let (result, faulted) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight));
    assert!(robot.lift_short, "the alarm is raised");
    assert!(!faulted);
    assert!(
        robot.ended_ms >= FORK.wait_ms,
        "the wait is the procedure's: {} ms",
        robot.ended_ms
    );
    assert!(robot.held_at.iter().all(|at| *at == CONTACT));
    assert_eq!(robot.pose, CONTACT, "never left the entry node");
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
    assert!(!robot.work_held, "the hold went with the drive in");
}

#[test]
fn a_drive_in_that_ends_before_the_lift_is_there_stops_the_robot_on_the_dock() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    // The way in lands in 3 cycles, the lift takes some 27.
    let mut robot = forked(&spec, false, FORK, 40);

    let (result, _) = robot.run(&fork_step(&spec, TransferDirection::Receive));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::LiftHeight));
    assert!(robot.lift_short, "the alarm is raised");
    assert!(
        (robot.pose.x - DOCK.x).abs() < 1e-9,
        "on the dock: {:?}",
        robot.pose
    );
    assert_eq!(robot.legs, [drawn_dock().into.leg], "no backing out");
    assert_eq!(robot.lift_orders, [UNDER], "no transfer");
}

#[test]
fn a_port_without_its_offset_or_too_low_for_the_fork_is_refused_before_anything_moves() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let model = DockingModel {
        fork: Some(FORK),
        ..DockingModel::default()
    };
    let start = |step: &EquipmentStep| {
        PortWork::start(step, CONTACT, &Place::Dock(drawn_dock()), &model, 0).map(|_| ())
    };

    let unmeasured = step(&spec, TransferDirection::Receive, 0);
    assert_eq!(start(&unmeasured), Err(NO_OFFSET.to_owned()));

    let mut low = fork_step(&spec, TransferDirection::Receive);
    low.contact_offset.as_mut().unwrap().z_mm = 100;
    assert_eq!(start(&low), Err(OUT_OF_REACH.to_owned()));
    low.contact_offset.as_mut().unwrap().z_mm = 130;
    assert_eq!(start(&low), Ok(()), "comes in at the lift's down end-stop");
    low.contact_offset.as_mut().unwrap().z_mm = 1_551;
    assert_eq!(
        start(&low),
        Err(OUT_OF_REACH.to_owned()),
        "cannot lift it over"
    );
    low.contact_offset.as_mut().unwrap().z_mm = 1_550;
    assert_eq!(start(&low), Ok(()), "lifts it to the up end-stop");
}
