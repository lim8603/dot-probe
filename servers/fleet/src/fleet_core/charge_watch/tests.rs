use super::super::tests::{
    charge_core, charge_input, en_route_to_dock, late_reporting, standing, stop_sent,
    task_mismatch, through_the_ledger,
};
use super::super::{
    CHARGE_TRIP_LATE_CODE, ChargeStage, DEFAULT_TICK_DT_MS, HANDSHAKE_STOP_MARGIN_MS, Reach,
    RobotInput, TRIP_CHECK_MS, Uuid,
};

/// A robot on its way to charge spends what it drains driving on the way
/// its route covers, and what it drains standing on the time the trip
/// takes beyond that: the slack for traffic is time stood, not driven.
#[test]
fn a_trips_slack_is_judged_at_the_standing_drain() {
    let (robot, mut core, on_its_way, eta) = en_route_to_dock();
    // The route costs six hundredths of the eight the robot has to spare.
    let route = 0.06 / (eta * 1000.0);
    core.drive_drains.insert(robot, route);
    core.stand_drains.insert(robot, 0.000_000_1);
    core.begin_tick(std::slice::from_ref(&on_its_way));
    core.finish_tick();
    assert!(
        standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_none(),
        "the slack stood at a trickle"
    );

    core.stand_drains.insert(robot, route);
    for _ in 0..=(TRIP_CHECK_MS / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&on_its_way));
        core.finish_tick();
    }
    assert!(
        standing(&core, CHARGE_TRIP_LATE_CODE, robot).is_some(),
        "the slack stood as dear as driving"
    );
}

/// A robot that reports a top speed below its drive grade's cruise, as one
/// low on battery drives, is judged by the time the way takes at that
/// speed; at its cruise the same drain gets it there.
#[test]
fn a_robot_driving_slower_than_its_cruise_is_judged_at_its_pace() {
    assert!(!late_reporting(None), "at its cruise");
    assert!(late_reporting(Some((0.25, false))), "at a quarter of it");
}

/// A top held down for the warning fields over a lasting one keeps the
/// lasting one; a robot that reports none lets it go.
#[test]
fn a_trip_keeps_the_lasting_top_under_a_passing_one() {
    let robot = Uuid::new_v4();
    let mut core = charge_core();
    let mut input = charge_input(robot, 0.0, 0.0, true, 0.6, vec![]);
    let cruise = core
        .world
        .as_ref()
        .expect("a world")
        .travel(&Reach::of(&input))
        .cruise_mps;
    let mut pace = |top: Option<f64>, passing: bool| {
        input.drive.top = top.map(|share| cruise * share);
        input.drive.top_passing = passing;
        core.read_trip_tops(std::slice::from_ref(&input));
        core.trip_pace(&input)
    };
    let near = |got: f64, want: f64| (got - want).abs() < 1e-9;
    assert!(near(pace(Some(0.2), true), 1.0), "a passing top alone");
    assert!(near(pace(Some(0.5), false), 2.0), "a lasting top");
    assert!(near(pace(Some(0.2), true), 2.0), "a passing top over it");
    assert!(near(pace(None, false), 1.0), "none reported");
}

/// A robot whose charge trip was given up and which keeps driving to the
/// charger it left, the stop not answered, is told to stop the drive again
/// once the stop's bound runs out, and is not taken for one on work the
/// fleet does not hold.
fn a_given_up_trip_left_unanswered_stops_its_drive(restart: bool) {
    let robot = Uuid::new_v4();
    let mut before = charge_core();
    before.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    let nav_task = before.charge_assignments[&robot].nav_task;
    before
        .charge_assignments
        .get_mut(&robot)
        .expect("a charge cycle")
        .stage = ChargeStage::EnRoute;
    assert!(before.give_up_trip(robot).is_some());

    let mut core = if restart {
        let mut core = charge_core();
        core.restore(through_the_ledger(&before, &[]));
        core
    } else {
        before
    };
    let still_driving = RobotInput {
        reported_task: Some(nav_task),
        reported_executing: Some(nav_task),
        ..charge_input(robot, 5.0, 0.0, false, 0.2, vec![])
    };
    let mut stopped = false;
    for _ in 0..=(HANDSHAKE_STOP_MARGIN_MS / DEFAULT_TICK_DT_MS + 1) {
        let out = core.begin_tick(std::slice::from_ref(&still_driving));
        stopped |= stop_sent(&out, robot, nav_task);
    }
    assert!(!core.charge_assignments.contains_key(&robot), "{restart}");
    assert!(stopped, "the drive is stopped again ({restart})");
    assert_ne!(
        task_mismatch(&core, robot).as_deref(),
        Some("unknown"),
        "{restart}"
    );
}

#[test]
fn a_given_up_trip_left_unanswered_stops_its_drive_without_a_restart() {
    a_given_up_trip_left_unanswered_stops_its_drive(false);
}

#[test]
fn a_given_up_trip_whose_answer_a_restart_lost_stops_its_drive() {
    a_given_up_trip_left_unanswered_stops_its_drive(true);
}
