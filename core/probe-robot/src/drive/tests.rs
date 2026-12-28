use super::*;

/// A single-steer wheel's feedback reads the angle its servo reached, not the
/// one asked for; the drive speed is the asked one.
#[test]
fn a_steering_wheel_reports_the_angle_it_reached() {
    let mut drive = VirtualDrive::new(KinematicsModel::SingleSteer, 45.0_f64.to_radians());
    let target = WheelVelocities::SingleSteer {
        steering_angle: 20.0_f64.to_radians(),
        drive_speed: 1.0,
    };
    let WheelVelocities::SingleSteer {
        steering_angle,
        drive_speed,
    } = drive.drive(&target, 0.02)
    else {
        panic!("single steer");
    };
    let servo = SteeringServo::new();
    assert!(
        (steering_angle - servo.max_rate * 0.02).abs() < 1e-12,
        "{steering_angle}"
    );
    assert!((drive_speed - 1.0).abs() < 1e-12, "{drive_speed}");
    assert_eq!(drive.feedback(), drive.drive(&target, 0.0));
}

/// The wheels of a drive without a steering servo turn as asked at once.
#[test]
fn a_drive_without_steering_turns_its_wheels_as_asked() {
    let mut drive = VirtualDrive::new(KinematicsModel::Differential, 0.0);
    assert_eq!(drive.feedback(), standing(KinematicsModel::Differential));
    let target = WheelVelocities::Differential {
        left: 0.4,
        right: 0.6,
    };
    assert_eq!(drive.drive(&target, 0.02), target);
}

/// A lagging drive's wheel reaches about 63 % of a step after one time constant
/// and delivers its ratio of that.
#[test]
fn a_lagging_wheel_follows_a_step_by_its_time_constant_and_ratio() {
    let mut drive = LaggingDrive::new(KinematicsModel::Differential, 0.0, 0.1, 0.9);
    let target = WheelVelocities::Differential {
        left: 1.0,
        right: 1.0,
    };
    let mut fed = drive.feedback();
    for _ in 0..10 {
        fed = drive.drive(&target, 0.01);
    }
    let WheelVelocities::Differential { left, right } = fed else {
        panic!("differential");
    };
    let expected = 0.9 * (1.0 - (-1.0_f64).exp());
    assert!((left - expected).abs() < 1e-12, "{left} vs {expected}");
    assert!((right - expected).abs() < 1e-12, "{right}");
}
