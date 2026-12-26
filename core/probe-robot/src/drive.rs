//! The robot's wheel drives as the control loop sees them: wheel targets go out,
//! what the wheels did comes back.
//!
//! The runtime commands the drive every tick and moves its odometry by the
//! drive's feedback, never by its own command, so what the robot reports it
//! drove is what its wheels say they turned. A simulated robot drives a
//! [`VirtualDrive`]; a robot with real drives reads its wheel encoders and
//! steering feedback through the same seam. See ADR-098.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::motor::{MotorController, SteeringServo};
use crate::types::{KinematicsModel, VelocityCommand, WheelVelocities};

/// A robot's wheel drives: what the control loop asks of them and what their
/// feedback reads back.
pub trait WheelDrive: std::fmt::Debug + Send + Sync {
    /// Drives toward `target` for `dt` seconds and returns what the wheels'
    /// feedback reads at the end of it.
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities;

    /// What the wheels' feedback last read: the wheels standing still, straight
    /// ahead, before the first [`drive`](Self::drive).
    fn feedback(&self) -> WheelVelocities;

    /// What each steering wheel's limit and home switches last read, the
    /// single-steer or front wheel first and the rear one second; `None` for a
    /// wheel whose drive reports none, as a drive without steering does.
    fn steer_switches(&self) -> [Option<SteerSwitches>; 2] {
        [None, None]
    }
}

/// A steering drive's limit and home switches, as its digital inputs read them
/// (`CiA 402` object `0x60FD`): `true` is a switch detecting its cam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SteerSwitches {
    pub negative: bool,
    pub positive: bool,
    pub home: bool,
}

impl SteerSwitches {
    /// What `input` reads.
    #[must_use]
    pub const fn reads(self, input: SwitchInput) -> bool {
        match input {
            SwitchInput::Negative => self.negative,
            SwitchInput::Positive => self.positive,
            SwitchInput::Home => self.home,
        }
    }
}

/// One of a steering drive's switch inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchInput {
    Negative,
    Positive,
    Home,
}

/// Where a steering wheel's switch detects its cam: from `from_rad` to `to_rad`
/// of the wheel's angle, both included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteerSwitch {
    /// The wheel: 0 for the single-steer or front wheel, 1 for the rear one.
    pub steer: usize,
    pub input: SwitchInput,
    pub from_rad: f64,
    pub to_rad: f64,
}

impl SteerSwitch {
    /// Whether the switch detects its cam with the wheel at `angle` (rad).
    #[must_use]
    pub fn detects_at(&self, angle: f64) -> bool {
        (self.from_rad..=self.to_rad).contains(&angle)
    }
}

/// What `switches` read with the steering wheels at `angles`, for the first
/// `wheels` wheels; the others read `None`.
#[must_use]
pub fn switches_at(
    switches: &[SteerSwitch],
    angles: [f64; 2],
    wheels: usize,
) -> [Option<SteerSwitches>; 2] {
    let mut read = [None, None];
    for (steer, slot) in read.iter_mut().enumerate().take(wheels) {
        let mut wheel = SteerSwitches::default();
        for switch in switches.iter().filter(|s| s.steer == steer) {
            let on = switch.detects_at(angles[steer]);
            match switch.input {
                SwitchInput::Negative => wheel.negative |= on,
                SwitchInput::Positive => wheel.positive |= on,
                SwitchInput::Home => wheel.home |= on,
            }
        }
        *slot = Some(wheel);
    }
    read
}

/// How many steering wheels `model` has.
#[must_use]
pub const fn steering_wheels(model: KinematicsModel) -> usize {
    match model {
        KinematicsModel::SingleSteer => 1,
        KinematicsModel::DoubleSteer => 2,
        KinematicsModel::Differential | KinematicsModel::Mecanum => 0,
    }
}

/// The steering angles `wheels` reads, the single-steer or front wheel first;
/// zero for a wheel the drive has not.
#[must_use]
pub const fn steering_angles(wheels: &WheelVelocities) -> [f64; 2] {
    match *wheels {
        WheelVelocities::SingleSteer { steering_angle, .. } => [steering_angle, 0.0],
        WheelVelocities::DoubleSteer {
            front_steering,
            rear_steering,
            ..
        } => [front_steering, rear_steering],
        WheelVelocities::Differential { .. } | WheelVelocities::Mecanum { .. } => [0.0, 0.0],
    }
}

/// The wheels of `model` standing still, their steering at `angles`.
#[must_use]
pub fn steering_still(model: KinematicsModel, angles: [f64; 2]) -> WheelVelocities {
    match model {
        KinematicsModel::SingleSteer => WheelVelocities::SingleSteer {
            steering_angle: angles[0],
            drive_speed: 0.0,
        },
        KinematicsModel::DoubleSteer => WheelVelocities::DoubleSteer {
            front_steering: angles[0],
            rear_steering: angles[1],
            front_drive: 0.0,
            rear_drive: 0.0,
        },
        KinematicsModel::Differential | KinematicsModel::Mecanum => standing(model),
    }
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
///
/// Its steering wheels' switches read as the model says they are fitted
/// ([`with_switches`](Self::with_switches)), at the angles the feedback reads.
#[derive(Debug, Clone)]
pub struct VirtualDrive {
    steering: Option<SteeringServo>,
    last: WheelVelocities,
    wheels: usize,
    switches: Vec<SteerSwitch>,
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
            wheels: steering_wheels(model),
            switches: Vec::new(),
        }
    }

    /// The same drive with its steering wheels' switches fitted as `switches`
    /// says; without any, a steering wheel's drive reports none.
    #[must_use]
    pub fn with_switches(mut self, switches: Vec<SteerSwitch>) -> Self {
        self.switches = switches;
        self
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

    fn steer_switches(&self) -> [Option<SteerSwitches>; 2] {
        if self.switches.is_empty() {
            return [None, None];
        }
        switches_at(&self.switches, steering_angles(&self.last), self.wheels)
    }
}

/// A person's hand on a simulated robot's wheels, for a simulation to have the robot
/// moved by: while somebody holds it, the wheels turn as they drive and not as the robot
/// asks. Every clone is a hand on the same robot. See ADR-101.
#[derive(Debug, Clone, Default)]
pub struct HandOnWheels {
    held: Arc<AtomicBool>,
    /// How the robot is driven, forward (m/s) and turning (rad/s), as the bits of two
    /// `f32`: one word, so the control loop never reads half of a change.
    drives: Arc<AtomicU64>,
}

impl HandOnWheels {
    /// Takes the wheels, standing still until driven; `None` while somebody holds them.
    #[must_use]
    pub fn take(&self) -> Option<Grip> {
        if self.held.load(Ordering::Acquire) {
            return None;
        }
        self.drives.store(0, Ordering::Release);
        let taken = !self.held.swap(true, Ordering::AcqRel);
        taken.then(|| Grip(self.clone()))
    }

    /// How the person drives the robot now; `None` while nobody holds the wheels.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each half of the word is cut out on purpose"
    )]
    fn driven(&self) -> Option<VelocityCommand> {
        self.held.load(Ordering::Acquire).then(|| {
            let bits = self.drives.load(Ordering::Acquire);
            let (linear, angular) = ((bits >> 32) as u32, bits as u32);
            VelocityCommand::new(
                f32::from_bits(linear).into(),
                f32::from_bits(angular).into(),
            )
        })
    }
}

/// A simulated robot's wheels held by a person, who lets go as this drops.
#[derive(Debug)]
pub struct Grip(HandOnWheels);

impl Grip {
    /// Drives the robot forward and turns it as `command` says from now on.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a hand's speed needs no more than an f32 holds"
    )]
    pub fn drives(&self, command: &VelocityCommand) {
        let linear = u64::from((command.linear as f32).to_bits());
        let angular = u64::from((command.angular as f32).to_bits());
        self.0
            .drives
            .store(linear << 32 | angular, Ordering::Release);
    }
}

impl Drop for Grip {
    fn drop(&mut self) {
        self.0.held.store(false, Ordering::Release);
    }
}

/// A simulated robot's drive a person can take over: it turns the wheels as `hand` does
/// while somebody holds it, and as the robot asks otherwise.
#[derive(Debug)]
pub(crate) struct HandDrivenDrive {
    own: Box<dyn WheelDrive>,
    motor: MotorController,
    hand: HandOnWheels,
}

impl HandDrivenDrive {
    /// `own` under `hand`, whose driving `motor` works out the wheels of.
    pub(crate) fn new(
        own: Box<dyn WheelDrive>,
        motor: MotorController,
        hand: HandOnWheels,
    ) -> Self {
        Self { own, motor, hand }
    }
}

impl WheelDrive for HandDrivenDrive {
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
        match self.hand.driven() {
            Some(command) => self.own.drive(&self.motor.compute(&command), dt),
            None => self.own.drive(target, dt),
        }
    }

    fn feedback(&self) -> WheelVelocities {
        self.own.feedback()
    }

    fn steer_switches(&self) -> [Option<SteerSwitches>; 2] {
        self.own.steer_switches()
    }
}

/// How a [`SteerFaultDrive`]'s wheel fails.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteerFault {
    /// The wheel turns the other way, and its encoder reads where it turned.
    Reversed,
    /// The wheel turns the other way, and its encoder reads it as turned the way
    /// asked: the encoder's sign flipped along with the motor's. Only the
    /// switches tell.
    EncoderReversed,
    /// The wheel settles this far off the angle asked (rad).
    Offset(f64),
    /// The wheel turns at this share of its servo's rate.
    Slow(f64),
    /// The wheel does not turn.
    Stuck,
}

/// A drive whose steering fails, for testing the steering check: every
/// steering wheel, a double-steer robot's too, follows its servo, and the one
/// named fails as its [`SteerFault`] says. The switches read where the wheels
/// physically stand; the feedback reads what the encoders say. Wheel speeds
/// are as asked.
#[derive(Debug, Clone)]
pub struct SteerFaultDrive {
    wheels: usize,
    servos: [SteeringServo; 2],
    fault: Option<(usize, SteerFault)>,
    switches: Vec<SteerSwitch>,
    /// Where each wheel physically stands (rad).
    physical: [f64; 2],
    last: WheelVelocities,
}

impl SteerFaultDrive {
    /// A `model` drive whose steering wheels steer no farther than `max_steer`
    /// (rad), wheel `fault.0` failing as `fault.1` says, with `switches` fitted.
    #[must_use]
    pub fn new(
        model: KinematicsModel,
        max_steer: f64,
        fault: Option<(usize, SteerFault)>,
        switches: Vec<SteerSwitch>,
    ) -> Self {
        let mut servo = SteeringServo::new();
        servo.max_angle = max_steer;
        let mut servos = [servo.clone(), servo];
        if let Some((wheel, SteerFault::Slow(share))) = fault {
            servos[wheel].max_rate *= share;
        }
        Self {
            wheels: steering_wheels(model),
            servos,
            fault,
            switches,
            physical: [0.0; 2],
            last: standing(model),
        }
    }
}

impl WheelDrive for SteerFaultDrive {
    fn drive(&mut self, target: &WheelVelocities, dt: f64) -> WheelVelocities {
        let asked = steering_angles(target);
        let mut read = [0.0; 2];
        for wheel in 0..self.wheels {
            let fault = self.fault.filter(|f| f.0 == wheel).map(|f| f.1);
            let want = match fault {
                Some(SteerFault::Reversed | SteerFault::EncoderReversed) => -asked[wheel],
                Some(SteerFault::Offset(off)) => asked[wheel] + off,
                _ => asked[wheel],
            };
            if fault != Some(SteerFault::Stuck) {
                self.physical[wheel] = self.servos[wheel].update(want, dt);
            }
            read[wheel] = if fault == Some(SteerFault::EncoderReversed) {
                -self.physical[wheel]
            } else {
                self.physical[wheel]
            };
        }
        self.last = match *target {
            WheelVelocities::SingleSteer { drive_speed, .. } => WheelVelocities::SingleSteer {
                steering_angle: read[0],
                drive_speed,
            },
            WheelVelocities::DoubleSteer {
                front_drive,
                rear_drive,
                ..
            } => WheelVelocities::DoubleSteer {
                front_steering: read[0],
                rear_steering: read[1],
                front_drive,
                rear_drive,
            },
            wheels => wheels,
        };
        self.last
    }

    fn feedback(&self) -> WheelVelocities {
        self.last
    }

    fn steer_switches(&self) -> [Option<SteerSwitches>; 2] {
        if self.switches.is_empty() {
            return [None, None];
        }
        switches_at(&self.switches, self.physical, self.wheels)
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
