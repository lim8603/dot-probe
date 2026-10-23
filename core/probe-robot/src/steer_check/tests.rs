use super::*;
use crate::drive::{
    SteerFault, SteerFaultDrive, WheelDrive, steering_angles, steering_still, steering_wheels,
};
use crate::types::KinematicsModel;

const TICK_MS: u64 = 20;

/// Whether `a` and `b` are the same angle, to rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

fn deg(d: f64) -> f64 {
    d.to_radians()
}

/// A cam each side of straight and one at straight: each side's switch detects
/// only on its side, so together they tell which way a wheel turned.
fn sided(wheels: usize) -> Vec<SteerSwitch> {
    (0..wheels)
        .flat_map(|steer| {
            [
                (SwitchInput::Negative, deg(-98.0), deg(-5.0)),
                (SwitchInput::Positive, deg(5.0), deg(98.0)),
                (SwitchInput::Home, deg(-2.0), deg(2.0)),
            ]
            .map(|(input, from_rad, to_rad)| SteerSwitch {
                steer,
                input,
                from_rad,
                to_rad,
            })
        })
        .collect()
}

/// Runs a check of a `model` robot whose drive fails as `fault` says, with
/// `fitted` switches on the drive and `spec` checking them; the outcome and how
/// long the check took (ms).
fn run(
    model: KinematicsModel,
    fault: Option<(usize, SteerFault)>,
    fitted: Vec<SteerSwitch>,
    spec: &SteerCheckSpec,
) -> (SteerOutcome, u64) {
    let wheels = steering_wheels(model);
    let mut drive = SteerFaultDrive::new(model, deg(98.0), fault, fitted);
    let mut check = SteerCheck::new(wheels, [0.0; 2]);
    for _ in 0..500 {
        let target = steering_still(model, check.asked(spec));
        let read = steering_angles(&drive.drive(&target, 0.02));
        if let Some(found) = check.step(spec, read, drive.steer_switches(), TICK_MS) {
            return (found, check.elapsed_ms());
        }
    }
    panic!("the check never ended");
}

fn failure(outcome: SteerOutcome) -> (usize, SteerFailure) {
    match outcome {
        SteerOutcome::Failed { wheel, failure, .. } => (wheel, failure),
        other => panic!("expected a failure, found {other:?}"),
    }
}

/// Sound steering passes, well inside the check's limit: the turns take about a
/// quarter of the time they may.
#[test]
fn sound_steering_passes_within_its_limit() {
    let spec = SteerCheckSpec::default();
    for model in [KinematicsModel::SingleSteer, KinematicsModel::DoubleSteer] {
        let (found, took) = run(model, None, Vec::new(), &spec);
        assert_eq!(found, SteerOutcome::Passed, "{model:?}");
        assert!(took < spec.limit_ms() / 2, "{model:?} took {took} ms");
    }
}

/// Sided switches that read where their cams are pass with the encoder.
#[test]
fn switches_that_read_where_their_cams_are_pass() {
    for model in [KinematicsModel::SingleSteer, KinematicsModel::DoubleSteer] {
        let spec = SteerCheckSpec {
            switches: sided(steering_wheels(model)),
            ..SteerCheckSpec::default()
        };
        let (found, _) = run(model, None, spec.switches.clone(), &spec);
        assert_eq!(found, SteerOutcome::Passed, "{model:?}");
    }
}

/// A wheel turning the other way fails as reversed on its first turn, long before
/// it would reach the angle; a double-steer robot names the wheel.
#[test]
fn a_wheel_turning_the_other_way_fails_reversed_at_once() {
    let spec = SteerCheckSpec::default();
    for (model, wheel) in [
        (KinematicsModel::SingleSteer, 0),
        (KinematicsModel::DoubleSteer, 0),
        (KinematicsModel::DoubleSteer, 1),
    ] {
        let (found, took) = run(
            model,
            Some((wheel, SteerFault::Reversed)),
            Vec::new(),
            &spec,
        );
        assert_eq!(failure(found), (wheel, SteerFailure::Reversed), "{model:?}");
        assert!(took <= 3 * TICK_MS, "{model:?} took {took} ms");
    }
}

/// A wheel whose encoder is reversed along with its motor reads as asked, so the
/// encoder passes it; a sided switch fails it. A home switch alone cannot tell.
#[test]
fn a_reversed_encoder_passes_the_encoder_and_fails_a_sided_switch() {
    let model = KinematicsModel::DoubleSteer;
    let fault = Some((1, SteerFault::EncoderReversed));
    let bare = SteerCheckSpec::default();
    let (found, _) = run(model, fault, Vec::new(), &bare);
    assert_eq!(
        found,
        SteerOutcome::Passed,
        "the encoder agrees with itself"
    );

    let spec = SteerCheckSpec {
        switches: sided(2),
        ..SteerCheckSpec::default()
    };
    let (found, _) = run(model, fault, spec.switches.clone(), &spec);
    assert_eq!(
        failure(found),
        (1, SteerFailure::Switch(SwitchInput::Negative))
    );

    let home: Vec<_> = sided(2)
        .into_iter()
        .filter(|s| s.input == SwitchInput::Home)
        .collect();
    let spec = SteerCheckSpec {
        switches: home.clone(),
        ..SteerCheckSpec::default()
    };
    let (found, _) = run(model, fault, home, &spec);
    assert_eq!(
        found,
        SteerOutcome::Passed,
        "home reads the same either side"
    );
}

/// A wheel that settles off the angle asked fails as off once a turn's time is
/// up, either side of it.
#[test]
fn a_wheel_settling_off_the_angle_fails_off() {
    let spec = SteerCheckSpec::default();
    for off in [deg(3.0), deg(-3.0)] {
        let (found, took) = run(
            KinematicsModel::SingleSteer,
            Some((0, SteerFault::Offset(off))),
            Vec::new(),
            &spec,
        );
        assert_eq!(failure(found), (0, SteerFailure::Off), "{off}");
        assert_eq!(took, spec.move_ms, "{off}");
    }
}

/// A wheel that turns too slowly fails as slow though it got more than halfway,
/// and one that does not turn fails the same.
#[test]
fn a_slow_or_stuck_wheel_fails_slow() {
    let spec = SteerCheckSpec::default();
    for fault in [SteerFault::Slow(0.05), SteerFault::Stuck] {
        let (found, _) = run(
            KinematicsModel::DoubleSteer,
            Some((0, fault)),
            Vec::new(),
            &spec,
        );
        assert_eq!(failure(found), (0, SteerFailure::Slow), "{fault:?}");
    }
}

/// A model that fits switches its drive does not report finds nothing.
#[test]
fn switches_the_drive_does_not_report_leave_it_unconfirmed() {
    let spec = SteerCheckSpec {
        switches: sided(1),
        ..SteerCheckSpec::default()
    };
    let (found, _) = run(KinematicsModel::SingleSteer, None, Vec::new(), &spec);
    assert_eq!(
        found,
        SteerOutcome::Unconfirmed(SteerUnconfirmed::NoSwitches)
    );
}

/// A check stopped before it is done finds nothing, asks the wheels straight, and
/// is judged no further.
#[test]
fn an_interrupted_check_finds_nothing_and_asks_straight() {
    let spec = SteerCheckSpec::default();
    let mut check = SteerCheck::new(1, [0.0; 2]);
    assert!(same(check.asked(&spec)[0], spec.sweep_rad));
    assert_eq!(check.step(&spec, [0.0; 2], [None; 2], TICK_MS), None);
    check.interrupt();
    let unconfirmed = Some(SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted));
    assert_eq!(check.outcome(), unconfirmed);
    assert!(check.asked(&spec).iter().all(|&a| same(a, 0.0)));
    assert_eq!(check.step(&spec, [0.0; 2], [None; 2], TICK_MS), None);
    check.interrupt();
    assert_eq!(check.outcome(), unconfirmed);
}

/// Swinging through the angle asked is not settling there.
#[test]
fn passing_through_the_angle_is_not_settling_there() {
    let spec = SteerCheckSpec::default();
    let mut check = SteerCheck::new(1, [0.0; 2]);
    let sweep = spec.sweep_rad;
    assert_eq!(check.step(&spec, [sweep, 0.0], [None; 2], 60), None);
    assert_eq!(check.step(&spec, [sweep * 1.5, 0.0], [None; 2], 20), None);
    assert_eq!(check.step(&spec, [sweep, 0.0], [None; 2], 60), None);
    assert!(same(check.asked(&spec)[0], sweep), "still the first turn");
    assert_eq!(check.step(&spec, [sweep, 0.0], [None; 2], 40), None);
    assert!(same(check.asked(&spec)[0], -sweep), "settled for 100 ms");
}

/// The spec refuses what cannot check the robot.
#[test]
fn the_spec_refuses_what_cannot_check_the_robot() {
    let good = SteerCheckSpec::default();
    assert_eq!(good.check(2, deg(98.0)), Ok(()));
    assert!(good.check(0, deg(98.0)).is_err(), "no steering wheels");
    assert!(good.check(1, deg(5.0)).is_err(), "past the steering limit");
    let narrow = SteerCheckSpec {
        sweep_rad: deg(1.5),
        ..SteerCheckSpec::default()
    };
    assert!(
        narrow.check(1, deg(98.0)).is_err(),
        "sweep within twice the tolerance"
    );
    let unsettled = SteerCheckSpec {
        settle_ms: 1_000,
        ..SteerCheckSpec::default()
    };
    assert!(
        unsettled.check(1, deg(98.0)).is_err(),
        "settling as long as a turn"
    );
    let rear = SteerCheckSpec {
        switches: sided(2),
        ..SteerCheckSpec::default()
    };
    assert!(
        rear.check(1, deg(98.0)).is_err(),
        "a rear wheel on single steer"
    );
    let mut twice = sided(1);
    twice.push(twice[0]);
    let doubled = SteerCheckSpec {
        switches: twice,
        ..SteerCheckSpec::default()
    };
    assert!(doubled.check(1, deg(98.0)).is_err(), "one entry per input");
}
