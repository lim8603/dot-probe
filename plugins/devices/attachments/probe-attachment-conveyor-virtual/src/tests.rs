//! Runs are timed on the wall clock, so each test checks a run right after it starts
//! and well after it ends, never in between. The conveyor acts on commands at once
//! here but for the tests of its response time.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::Duration;

use probe_attachment::{AttachmentPort, AttachmentState, ConveyorMotion, ConveyorPort};

use super::{RESPONSE_MS, VirtualConveyor};

const RUN_MS: u64 = 60;
/// Long enough that a check right after the start always comes before the crossing.
const SLOW_RUN_MS: u64 = 60_000;

fn past_the_run() {
    sleep(Duration::from_millis(RUN_MS * 3));
}

/// A conveyor facing equipment whose material is `on_equipment`, with the robot
/// `loaded` or not; returns the conveyor and the equipment's material.
fn facing(run_ms: u64, loaded: bool, on_equipment: bool) -> (VirtualConveyor, Arc<AtomicBool>) {
    let material = Arc::new(AtomicBool::new(on_equipment));
    let peer = Arc::clone(&material);
    let conveyor = VirtualConveyor::new(
        "conveyor",
        run_ms,
        Arc::new(AtomicBool::new(loaded)),
        Box::new(move || Some(Arc::clone(&peer))),
    )
    .with_response(Duration::ZERO);
    (conveyor, material)
}

#[test]
fn running_forward_takes_the_payload_from_the_equipment_and_stops_loaded() {
    let (mut conveyor, material) = facing(RUN_MS, false, true);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    assert_eq!(conveyor.state(), AttachmentState::Working);

    past_the_run();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(conveyor.is_loaded());
    assert!(!material.load(Ordering::Acquire));
}

#[test]
fn running_in_reverse_hands_the_payload_to_the_equipment_and_stops_empty() {
    let (mut conveyor, material) = facing(RUN_MS, true, false);
    conveyor.set_motion(ConveyorMotion::Reverse).unwrap();
    assert_eq!(conveyor.state(), AttachmentState::Working);

    past_the_run();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(!conveyor.is_loaded());
    assert!(material.load(Ordering::Acquire));
}

#[test]
fn the_payload_crosses_halfway_through_the_run_not_at_its_start() {
    let (mut conveyor, material) = facing(SLOW_RUN_MS, false, true);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    assert!(!conveyor.is_loaded());
    assert!(material.load(Ordering::Acquire));
}

#[test]
fn a_run_with_nothing_to_move_runs_on_until_stopped() {
    // Nothing on the equipment to take.
    let (mut empty, _) = facing(RUN_MS, false, false);
    empty.set_motion(ConveyorMotion::Forward).unwrap();
    // The equipment already holds a payload where this one would go.
    let (mut full, material) = facing(RUN_MS, true, true);
    full.set_motion(ConveyorMotion::Reverse).unwrap();

    past_the_run();
    assert_eq!(empty.state(), AttachmentState::Working);
    assert!(!empty.is_loaded());
    assert_eq!(full.state(), AttachmentState::Working);
    assert!(full.is_loaded());
    assert!(material.load(Ordering::Acquire));

    empty.cancel().unwrap();
    assert_eq!(empty.state(), AttachmentState::Idle);
}

#[test]
fn a_run_whose_sensor_already_reads_its_goal_stops_at_once() {
    let (mut conveyor, material) = facing(SLOW_RUN_MS, true, true);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(material.load(Ordering::Acquire), "nothing moved");
}

#[test]
fn a_run_stopped_before_the_crossing_moves_nothing() {
    let (mut conveyor, material) = facing(SLOW_RUN_MS, false, true);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    conveyor.cancel().unwrap();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(!conveyor.is_loaded());
    assert!(material.load(Ordering::Acquire));
}

#[test]
fn a_payload_run_off_with_nothing_faced_leaves_the_robot() {
    let mut conveyor = VirtualConveyor::new(
        "conveyor",
        RUN_MS,
        Arc::new(AtomicBool::new(true)),
        Box::new(|| None),
    )
    .with_response(Duration::ZERO);
    conveyor.set_motion(ConveyorMotion::Reverse).unwrap();
    past_the_run();
    assert!(!conveyor.is_loaded());
    assert_eq!(conveyor.state(), AttachmentState::Idle);
}

#[test]
fn nothing_faced_leaves_nothing_to_take() {
    let mut conveyor = VirtualConveyor::new(
        "conveyor",
        RUN_MS,
        Arc::new(AtomicBool::new(false)),
        Box::new(|| None),
    )
    .with_response(Duration::ZERO);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    past_the_run();
    assert!(!conveyor.is_loaded());
    assert_eq!(conveyor.state(), AttachmentState::Working);
}

/// Past a response time, and short of a run of [`SLOW_RUN_MS`].
fn past_the_response() {
    sleep(Duration::from_millis(RESPONSE_MS * 3));
}

/// A conveyor acts on a command a response time after it is given, and shows the
/// run before until then: a run just asked for still reads stopped, and a stop
/// just asked for still reads running. See ADR-108.
#[test]
fn a_command_is_acted_on_a_response_time_later_and_the_run_before_shows_until_then() {
    let material = Arc::new(AtomicBool::new(true));
    let peer = Arc::clone(&material);
    let mut conveyor = VirtualConveyor::new(
        "conveyor",
        SLOW_RUN_MS,
        Arc::new(AtomicBool::new(false)),
        Box::new(move || Some(Arc::clone(&peer))),
    );
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    assert_eq!(conveyor.state(), AttachmentState::Idle, "not yet running");
    past_the_response();
    assert_eq!(conveyor.state(), AttachmentState::Working);

    conveyor.cancel().unwrap();
    assert_eq!(
        conveyor.state(),
        AttachmentState::Working,
        "not yet stopped"
    );
    past_the_response();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(
        material.load(Ordering::Acquire),
        "stopped before the crossing"
    );
}
