//! The robot checks its steering standing still, on its own runtime. See ADR-090.

use super::*;
use crate::drive::{SteerFault, SteerFaultDrive, steering_angles};
use crate::steer_check::{SteerFailure, SteerOutcome, SteerUnconfirmed};

const TICK_MS: u64 = 20;

/// A `model` robot that checks its steering as the default spec says, its start
/// warning `warning_ms` long.
fn steering_robot(model: KinematicsModel, warning_ms: u64) -> RobotRuntime {
    let config = make_config()
        .with_kinematics(model, 0.6)
        .with_max_steer_angle(98.0_f64.to_radians())
        .with_start_warning(StartWarningConfig {
            warning_ms,
            ..StartWarningConfig::default()
        });
    let mut rt = RobotRuntime::new(config);
    rt.initialize().unwrap();
    rt.set_steer_check(Some(SteerCheckSpec::default()));
    rt
}

/// Ticks `rt` until its steering check finds what it finds; what it found and the
/// ticks it took.
fn until_found(rt: &mut RobotRuntime) -> (SteerOutcome, usize) {
    for ticks in 1..=500 {
        rt.tick(TICK_MS);
        if let Some(found) = rt.steer_check().outcome {
            return (found, ticks);
        }
    }
    panic!("the steering check never ended");
}

/// A sound robot of either steering kind passes standing where it stood, its
/// wheels straight again at the end.
#[test]
fn a_sound_robot_checks_its_steering_standing_where_it_stood() {
    for model in [KinematicsModel::SingleSteer, KinematicsModel::DoubleSteer] {
        let mut rt = steering_robot(model, 0);
        rt.tick(TICK_MS);
        let before = (rt.odometry.x(), rt.odometry.y(), rt.odometry.theta());
        rt.check_steering();
        assert_eq!(rt.steer_check().round, 1);
        let (found, _) = until_found(&mut rt);
        assert_eq!(found, SteerOutcome::Passed, "{model:?}");
        assert_eq!(
            (rt.odometry.x(), rt.odometry.y(), rt.odometry.theta()),
            before,
            "{model:?} moved"
        );
        let straight = steering_angles(&rt.drive.feedback());
        assert!(
            straight.iter().all(|a| a.abs() <= 1.0_f64.to_radians()),
            "{model:?} ends at {straight:?}"
        );
        assert!(rt.steer_check().elapsed_ms > 0);
    }
}

/// A double-steer robot whose rear wheel turns the other way fails naming it.
#[test]
fn a_reversed_rear_wheel_fails_the_check() {
    let model = KinematicsModel::DoubleSteer;
    let mut rt = steering_robot(model, 0);
    rt.set_drive(Box::new(SteerFaultDrive::new(
        model,
        98.0_f64.to_radians(),
        Some((1, SteerFault::Reversed)),
        Vec::new(),
    )));
    rt.check_steering();
    let (found, _) = until_found(&mut rt);
    assert!(
        matches!(
            found,
            SteerOutcome::Failed {
                wheel: 1,
                failure: SteerFailure::Reversed,
                ..
            }
        ),
        "{found:?}"
    );
}

/// The wheels turn only once the start warning is given, the check counted on
/// through it, and the drive straight after the check is not warned again: the
/// robot did not stand through it.
#[test]
fn the_check_waits_for_the_start_warning_and_the_drive_after_it_is_not_warned_again() {
    let warning_ms = 400;
    let mut rt = steering_robot(KinematicsModel::SingleSteer, warning_ms);
    rt.check_steering();
    assert_eq!(
        rt.steer_check().limit_ms,
        warning_ms + SteerCheckSpec::default().limit_ms(),
        "bounded by the warning and every turn"
    );
    for tick in 1..=warning_ms / TICK_MS {
        rt.tick(TICK_MS);
        assert!(rt.start_warning.is_warning(), "warning first");
        assert!(
            steering_angles(&rt.drive.feedback())[0].abs() < 1e-12,
            "turned early"
        );
        assert_eq!(rt.steer_check().elapsed_ms, tick * TICK_MS, "counted on");
    }
    let (found, _) = until_found(&mut rt);
    assert_eq!(found, SteerOutcome::Passed);

    let task = TaskSpec::new(Uuid::new_v4(), "out");
    rt.start_navigation(&task, vec![Waypoint::new(1.0, 0.0)])
        .unwrap();
    rt.tick(TICK_MS);
    assert!(!rt.start_warning.is_warning(), "warned twice");
    assert!(rt.current_velocity().linear > 0.0, "the drive out waits");
}

/// A check finds nothing when it is stopped, the operating switch leaves
/// automatic, or it cannot run at all: asked while driving, or of a model without
/// one.
#[test]
fn a_check_that_cannot_run_or_is_stopped_finds_nothing() {
    let unconfirmed = SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted);
    let model = KinematicsModel::SingleSteer;

    let mut rt = steering_robot(model, 0);
    rt.check_steering();
    rt.tick(TICK_MS);
    rt.emergency_stop();
    rt.tick(TICK_MS);
    assert_eq!(rt.steer_check().outcome, Some(unconfirmed), "stopped");

    let mut rt = steering_robot(model, 0);
    rt.check_steering();
    rt.tick(TICK_MS);
    rt.set_mode(RobotModeState::Manual);
    rt.tick(TICK_MS);
    assert_eq!(rt.steer_check().outcome, Some(unconfirmed), "manual");

    let mut rt = steering_robot(model, 0);
    let task = TaskSpec::new(Uuid::new_v4(), "away");
    rt.start_navigation(&task, vec![Waypoint::new(5.0, 0.0)])
        .unwrap();
    rt.tick(TICK_MS);
    rt.check_steering();
    assert_eq!(rt.steer_check().outcome, Some(unconfirmed), "driving");

    let mut rt = steering_robot(model, 0);
    rt.set_steer_check(None);
    rt.check_steering();
    assert_eq!(rt.steer_check().outcome, Some(unconfirmed), "no check");
}

/// A second check reads a new round, its outcome cleared until it finds one.
#[test]
fn a_second_check_reads_a_new_round() {
    let mut rt = steering_robot(KinematicsModel::DoubleSteer, 0);
    rt.check_steering();
    until_found(&mut rt);
    rt.check_steering();
    let report = rt.steer_check();
    assert_eq!((report.round, report.outcome), (2, None));
    assert_eq!(until_found(&mut rt).0, SteerOutcome::Passed);
}
