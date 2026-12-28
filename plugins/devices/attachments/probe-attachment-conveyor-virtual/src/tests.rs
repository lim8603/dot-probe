//! Runs are timed on the wall clock, so each test checks a run right after it starts
//! and well after it ends, never in between; a test that needs a moment in between
//! sets when the run started instead of sleeping to it. The conveyor acts on
//! commands at once here but for the tests of its response time.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use probe_attachment::{AttachmentPort, AttachmentState, ConveyorMotion, ConveyorPort};

use super::{RESPONSE_MS, Run, VirtualConveyor};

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

/// A conveyor notes when the run it acts on ends: a transfer's time after it
/// starts, and the moment it is told to stop.
#[test]
fn it_notes_when_its_run_ends() {
    let until = Arc::new(std::sync::Mutex::new(Instant::now()));
    let (conveyor, _) = facing(SLOW_RUN_MS, false, true);
    let mut conveyor = conveyor.with_work_until(Some(Arc::clone(&until)));
    let ends_in = || {
        until
            .lock()
            .unwrap()
            .saturating_duration_since(Instant::now())
    };

    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    let left = ends_in();
    assert!(
        left > Duration::from_millis(SLOW_RUN_MS - 100)
            && left <= Duration::from_millis(SLOW_RUN_MS),
        "{left:?}"
    );
    conveyor.set_motion(ConveyorMotion::Stop).unwrap();
    assert!(ends_in() < Duration::from_millis(100), "a stop ends it");
}

/// `conveyor` noting when its run ends; returns it with whether, as noted now, it
/// still works.
fn noting(conveyor: VirtualConveyor) -> (VirtualConveyor, impl Fn() -> bool) {
    let until = Arc::new(std::sync::Mutex::new(Instant::now()));
    let conveyor = conveyor.with_work_until(Some(Arc::clone(&until)));
    (conveyor, move || Instant::now() < *until.lock().unwrap())
}

/// A run with nothing to move runs on past its transfer's time, and works for as
/// long as it does; once the payload comes and crosses, it stops and works no more.
#[test]
fn a_run_that_runs_on_past_its_transfer_works_until_it_stops() {
    let (conveyor, material) = facing(RUN_MS, false, false);
    let (mut conveyor, works) = noting(conveyor);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();

    past_the_run();
    assert_eq!(conveyor.state(), AttachmentState::Working);
    assert!(works(), "still running");

    material.store(true, Ordering::Release);
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(conveyor.is_loaded());
    assert!(!works(), "stopped at its goal");
}

/// A run whose sensor already reads its goal stops at once, and so does not work.
#[test]
fn a_run_at_its_goal_from_the_start_does_not_work() {
    let (conveyor, _) = facing(SLOW_RUN_MS, true, true);
    let (mut conveyor, works) = noting(conveyor);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(!works());
}

/// A stop not yet acted on ends the work when it will be, and the run before works
/// until then.
#[test]
fn a_delayed_stop_ends_the_work_when_it_is_acted_on() {
    let material = Arc::new(AtomicBool::new(false));
    let peer = Arc::clone(&material);
    let (mut conveyor, works) = noting(
        VirtualConveyor::new(
            "conveyor",
            SLOW_RUN_MS,
            Arc::new(AtomicBool::new(false)),
            Box::new(move || Some(Arc::clone(&peer))),
        )
        .with_response(Duration::from_millis(200)),
    );
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    sleep(Duration::from_millis(250));
    conveyor.cancel().unwrap();
    assert!(works(), "running until the stop is acted on");

    sleep(Duration::from_millis(400));
    assert!(!works(), "with no look at it since the stop was given");
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(!works());
}

/// A run that reaches its goal works until its transfer is done, and no longer.
#[test]
fn a_run_that_reaches_its_goal_works_until_its_transfer_is_done() {
    let (conveyor, _) = facing(RUN_MS, false, true);
    let (mut conveyor, works) = noting(conveyor);
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    assert!(works());

    past_the_run();
    assert_eq!(conveyor.state(), AttachmentState::Idle);
    assert!(!works());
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

/// Sets `conveyor` running `motion` since `age` ago, its sensor reading `loaded`
/// then, with `next` given to be acted on `due` ago.
fn running_since(
    conveyor: &VirtualConveyor,
    motion: ConveyorMotion,
    age: Duration,
    loaded: bool,
    next: ConveyorMotion,
    due: Duration,
) {
    let now = Instant::now();
    let ago = |by: Duration| {
        now.checked_sub(by)
            .expect("the clock runs past a test's run")
    };
    let mut runs = conveyor.runs();
    runs.run = Run::begin(motion, ago(age), loaded);
    runs.next = Some((next, ago(due)));
}

/// The run before a delayed stop goes on until the stop is acted on: a crossing
/// it makes in that time stands, even with no look at the conveyor in between.
#[test]
fn a_delayed_stop_keeps_a_crossing_made_before_it_is_acted_on() {
    let (conveyor, material) = facing(100, false, true);
    // Crosses at 50 ms into the run; the stop is acted on at 60 ms.
    running_since(
        &conveyor,
        ConveyorMotion::Forward,
        Duration::from_millis(80),
        false,
        ConveyorMotion::Stop,
        Duration::from_millis(20),
    );
    assert!(conveyor.is_loaded(), "crossed before the stop");
    assert!(!material.load(Ordering::Acquire));
    assert_eq!(conveyor.state(), AttachmentState::Idle);
}

/// A stop acted on before the crossing moves nothing, however late the conveyor is
/// looked at: the run before goes on until the stop and no further.
#[test]
fn a_stop_acted_on_before_the_crossing_moves_nothing_when_looked_at_late() {
    let (conveyor, material) = facing(100, false, true);
    // The stop is acted on at 30 ms into the run, short of the crossing at 50 ms.
    running_since(
        &conveyor,
        ConveyorMotion::Forward,
        Duration::from_millis(80),
        false,
        ConveyorMotion::Stop,
        Duration::from_millis(50),
    );
    assert!(!conveyor.is_loaded());
    assert!(material.load(Ordering::Acquire));
    assert_eq!(conveyor.state(), AttachmentState::Idle);
}

/// A run taken up in place of another starts from the load the run before left
/// when it is acted on.
#[test]
fn a_delayed_reverse_starts_from_the_load_the_run_before_left() {
    let (conveyor, material) = facing(100, false, true);
    // Forward crosses at 50 ms; the reverse is acted on at 60 ms and is 20 ms in,
    // short of its own crossing.
    running_since(
        &conveyor,
        ConveyorMotion::Forward,
        Duration::from_millis(80),
        false,
        ConveyorMotion::Reverse,
        Duration::from_millis(20),
    );
    assert!(conveyor.is_loaded(), "taken on by the run before");
    assert!(!material.load(Ordering::Acquire));
    assert_eq!(conveyor.state(), AttachmentState::Working, "reversing");
}

/// A run replaced before its crossing makes no crossing after it, however late the
/// conveyor is looked at.
#[test]
fn a_run_replaced_before_its_crossing_makes_none_after_it() {
    let (conveyor, material) = facing(100, false, true);
    // Forward would cross at 50 ms, but the reverse is acted on at 30 ms; with
    // nothing on board the reverse is at its goal and stops at once.
    running_since(
        &conveyor,
        ConveyorMotion::Forward,
        Duration::from_millis(80),
        false,
        ConveyorMotion::Reverse,
        Duration::from_millis(50),
    );
    assert!(!conveyor.is_loaded());
    assert!(material.load(Ordering::Acquire));
    assert_eq!(conveyor.state(), AttachmentState::Idle);
}

/// Through the commands themselves: a stop given before the crossing but acted on
/// after it leaves the payload taken, with no look at the conveyor in between.
#[test]
fn a_stop_given_before_the_crossing_and_acted_on_after_it_leaves_the_payload_taken() {
    let material = Arc::new(AtomicBool::new(true));
    let peer = Arc::clone(&material);
    // Crosses 150 ms into the run; each command is acted on 200 ms after it is given.
    let mut conveyor = VirtualConveyor::new(
        "conveyor",
        300,
        Arc::new(AtomicBool::new(false)),
        Box::new(move || Some(Arc::clone(&peer))),
    )
    .with_response(Duration::from_millis(200));
    conveyor.set_motion(ConveyorMotion::Forward).unwrap();
    // The run is about 50 ms in when the stop is given, and 250 ms in when it is
    // acted on.
    sleep(Duration::from_millis(250));
    conveyor.cancel().unwrap();
    sleep(Duration::from_millis(400));
    assert!(conveyor.is_loaded());
    assert!(!material.load(Ordering::Acquire));
    assert_eq!(conveyor.state(), AttachmentState::Idle);
}
