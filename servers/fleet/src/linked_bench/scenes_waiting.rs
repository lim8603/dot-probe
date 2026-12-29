//! What the console is told of work that waits: for a robot to be given it, or for the robot
//! that has it.

use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::HostOrder;
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::scenes::crossing;
use super::wire::BenchRobot;
use super::{Bench, Log};
use crate::overrides::Overrides;
use crate::wire::MissionLive;

/// How long a scene's work may take; far past what any of them needs.
const PATIENCE: Duration = Duration::from_mins(8);

/// The mission of `order` as the console is told of it.
fn live(bench: &Bench, order: &str) -> MissionLive {
    let told = bench.orders[order].as_ref().expect("it was taken in");
    let run = bench.run.as_ref().expect("a fleet runs");
    let frame = crate::serve::build_update(&run.fleet, 0, Vec::new());
    let mut missions = frame.missions.into_iter();
    let its = missions.find(|m| m.mission_id == told.mission_ids[0]);
    its.expect("in the frame")
}

/// People switch `robot` off or on again.
fn switch(bench: &mut Bench, robot: Uuid, on: bool) {
    let id = robot.to_string();
    let set = Overrides::from_wire([("robot", id.as_str(), on)]);
    bench.fleet().set_overrides(set);
}

/// A robot people switch off ends the drive it is on and is given no more. The work it has
/// waits for it, and only work no robot has waits to be given to one.
#[tokio::test(start_paused = true)]
async fn work_that_waits_for_its_own_robot_does_not_wait_to_be_given_one() {
    let log = Log::new();
    let spec = OurSpec {
        id: Uuid::new_v4(),
        serial: "OUR-01",
        at: (-20.0, 0.0),
        lag: Duration::from_millis(100),
        dials: Dials::BeforeThePort,
    };
    let robot: Arc<dyn BenchRobot> = Arc::new(OurRobot::new(&spec, &log));
    let mut bench = Bench::new(crossing(), vec![Arc::clone(&robot)], log);
    bench.start_fleet().await;
    bench.submit(HostOrder::new("T-1", "M", "K", "pallet"));
    let on_its_way = |_: &Bench| robot.standing().0 > -15.0;
    bench.until(PATIENCE, "it is on its way", on_its_way).await;
    assert!(!live(&bench, "T-1").waiting_for_robot);

    switch(&mut bench, robot.id(), false);
    bench
        .until(PATIENCE, "the drive is done", |b| {
            live(b, "T-1").completed_tasks == 1
        })
        .await;
    bench.submit(HostOrder::new("T-2", "M", "K", "pallet"));
    bench.pass(Duration::from_secs(5)).await;
    let first = live(&bench, "T-1");
    assert_eq!(first.completed_tasks, 1, "it stands between two tasks");
    assert!(!first.waiting_for_robot, "it has its robot");
    assert!(live(&bench, "T-2").waiting_for_robot, "no robot has it");

    switch(&mut bench, robot.id(), true);
    bench
        .until(PATIENCE, "both are done", |b| {
            b.is_completed("T-1") && b.is_completed("T-2")
        })
        .await;
}
