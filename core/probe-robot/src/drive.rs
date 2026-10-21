//! The robot's wheel drives as the control loop sees them: wheel targets go out,
//! what the wheels did comes back.
//!
//! The runtime commands the drive every tick and moves its odometry by the
//! drive's feedback, never by its own command, so what the robot reports it
//! drove is what its wheels say they turned. A simulated robot drives a
//! [`VirtualDrive`]; a robot with real drives reads its wheel encoders and
//! steering feedback through the same seam. See ADR-098.

use crate::motor::SteeringServo;
use crate::types::{KinematicsModel, WheelVelocities};

/// A robot's wheel drives: what the control loop asks of them and what their
/// feedback reads back.
pub trait WheelDrive: std::fmt::Debug + Send + Sync {
    /// Drives toward `target` for `dt` seconds and returns what the wheels'
    /// feedback reads at the end of it.
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities;

    /// What the wheels' feedback last read: the wheels standing still, straight
    /// ahead, before the first [`drive`](Self::drive).
    fn feedback(&self) -> WheelVelocities;
}

/// The wheels of `model` standing still, straight ahead.
#[must_use]
pub fn standing(model: KinematicsModel) -> WheelVelocities {
    match model {
        KinematicsModel::Differential => WheelVelocities::Differential {
            left: 0.0,
            right: 0.0,
        },
        KinematicsModel::SingleSteer => WheelVelocities::SingleSteer {
            steering_angle: 0.0,
            drive_speed: 0.0,
        },
        KinematicsModel::Mecanum => WheelVelocities::Mecanum {
            front_left: 0.0,
            front_right: 0.0,
            rear_left: 0.0,
            rear_right: 0.0,
        },
        KinematicsModel::DoubleSteer => WheelVelocities::DoubleSteer {
            front_steering: 0.0,
            rear_steering: 0.0,
            front_drive: 0.0,
            rear_drive: 0.0,
        },
    }
}

/// The drive of a simulated robot: every wheel turns at its target speed at
/// once, and a single-steer wheel steers only as fast as its servo turns it.
///
/// The feedback carries the angle the servo reached, not the one asked for, so
/// a robot whose wheel is still steering moves along the angle it has.
#[derive(Debug, Clone)]
pub struct VirtualDrive {
    steering: Option<SteeringServo>,
    last: WheelVelocities,
}

impl VirtualDrive {
    /// The drive of a `model` robot whose single-steer wheel, if it has one,
    /// steers no farther than `max_steer` (rad) either way.
    #[must_use]
    pub fn new(model: KinematicsModel, max_steer: f64) -> Self {
        let steering = (model == KinematicsModel::SingleSteer).then(|| {
            let mut servo = SteeringServo::new();
            servo.max_angle = max_steer;
            servo
        });
        Self {
            steering,
            last: standing(model),
        }
    }
}

impl WheelDrive for VirtualDrive {
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
        self.last = match (*target, self.steering.as_mut()) {
            (
                WheelVelocities::SingleSteer {
                    steering_angle,
                    drive_speed,
                },
                Some(servo),
            ) => WheelVelocities::SingleSteer {
                steering_angle: servo.update(steering_angle, dt),
                drive_speed,
            },
            (wheels, _) => wheels,
        };
        self.last
    }

    fn feedback(&self) -> WheelVelocities {
        self.last
    }
}

/// A drive that is not ideal, for testing how the control loop copes with one:
/// each wheel's speed follows its target with a first-order lag, and the wheels
/// deliver only `ratio` of the speed they lag to. Steering is as in
/// [`VirtualDrive`].
///
/// The feedback reads what the wheels delivered, so the odometry sees the
/// shortfall; it is not wheel slip, which the encoders would not see.
#[derive(Debug, Clone)]
pub struct LaggingDrive {
    inner: VirtualDrive,
    /// The lag's time constant, s; 0 for none.
    tau: f64,
    /// The share of the lagged speed the wheels deliver.
    ratio: f64,
    /// Each wheel's speed after the lag, before `ratio`.
    lagged: WheelVelocities,
}

impl LaggingDrive {
    /// A `model` drive whose wheel speeds lag their targets by `tau` (s) and
    /// deliver `ratio` of it; steering as in [`VirtualDrive::new`].
    #[must_use]
    pub fn new(model: KinematicsModel, max_steer: f64, tau: f64, ratio: f64) -> Self {
        Self {
            inner: VirtualDrive::new(model, max_steer),
            tau: tau.max(0.0),
            ratio,
            lagged: standing(model),
        }
    }
}

impl WheelDrive for LaggingDrive {
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
        let gain = if self.tau > 0.0 {
            1.0 - (-dt / self.tau).exp()
        } else {
            1.0
        };
        self.lagged = map_speeds(target, &self.lagged, |want, had| {
            gain.mul_add(want - had, had)
        });
        let ratio = self.ratio;
        let delivered = map_speeds(&self.lagged, &self.lagged, |speed, _| speed * ratio);
        self.inner.drive(&delivered, dt)
    }

    fn feedback(&self) -> WheelVelocities {
        self.inner.feedback()
    }
}

/// `target` with each wheel speed set to `f(target's, prior's)`; its steering
/// angles kept. A `prior` of another drive type leaves `target` as it is.
fn map_speeds(
    target: &WheelVelocities,
    prior: &WheelVelocities,
    f: impl Fn(f64, f64) -> f64,
) -> WheelVelocities {
    match (*target, *prior) {
        (
            WheelVelocities::Differential { left, right },
            WheelVelocities::Differential {
                left: had_left,
                right: had_right,
            },
        ) => WheelVelocities::Differential {
            left: f(left, had_left),
            right: f(right, had_right),
        },
        (
            WheelVelocities::SingleSteer {
                steering_angle,
                drive_speed,
            },
            WheelVelocities::SingleSteer {
                drive_speed: had, ..
            },
        ) => WheelVelocities::SingleSteer {
            steering_angle,
            drive_speed: f(drive_speed, had),
        },
        (
            WheelVelocities::Mecanum {
                front_left,
                front_right,
                rear_left,
                rear_right,
            },
            WheelVelocities::Mecanum {
                front_left: prior_front_left,
                front_right: prior_front_right,
                rear_left: prior_rear_left,
                rear_right: prior_rear_right,
            },
        ) => WheelVelocities::Mecanum {
            front_left: f(front_left, prior_front_left),
            front_right: f(front_right, prior_front_right),
            rear_left: f(rear_left, prior_rear_left),
            rear_right: f(rear_right, prior_rear_right),
        },
        (
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                front_drive,
                rear_drive,
            },
            WheelVelocities::DoubleSteer {
                front_drive: had_front,
                rear_drive: had_rear,
                ..
            },
        ) => WheelVelocities::DoubleSteer {
            front_steering,
            rear_steering,
            front_drive: f(front_drive, had_front),
            rear_drive: f(rear_drive, had_rear),
        },
        (wheels, _) => wheels,
    }
}

#[cfg(test)]
mod tests;
