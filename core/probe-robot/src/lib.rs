//! `RobotRuntime` domain logic — state machine, kinematics, safety, motion control.
//!
//! This crate is shared by both simulation and real robots (BR-003).
//! No external I/O — pure domain logic only.
//!
//! Per ADR-013, algorithm Port traits (LocalizationPort, NavigationPort,
//! PerceptionPort) live in separate `core/probe-port-{slot}/` crates.
//! Algorithm implementations live under `algorithms/{slot}s/probe-{slot}-{name}/`.
//! This crate contains domain models and the common control skeleton only.

pub mod types;
pub mod state;
pub mod kinematics;
pub mod odometry;
pub mod motion;
pub mod path_follower;
pub mod motor;
pub mod safety;
pub mod sensor;
pub mod runtime;
pub mod transform;
pub mod error;

pub use types::{
    KinematicsModel, LocalizationStrategy, AlarmGrade, VelocityCommand, WheelVelocities, Waypoint,
    Pose, RobotVelocity, DoubleSteerMode, DriveMethod, DriveProfile,
    GridMetadata, ObstaclePoint, traversal_cost,
    // Sensor data types (TASK-034)
    ScannerType, LaserScan2D, SafetyFieldStatus, Point3D, PointCloud3D,
    CameraIntrinsics, DepthImage, ScanData,
    ImuCapability, ImuData,
    SensorStatus, SensorHealth,
};
pub use motion::{VelocityShaper, arrival_speed_limit, apply_arrival_limit};
pub use kinematics::{
    ForwardKinematics, create_forward_kinematics, normalize_angle, delta_theta,
    DifferentialFK, SingleSteerFK, DoubleSteerFK, MecanumFK,
};
pub use state::RobotInternalState;
pub use odometry::OdometryEngine;
pub use path_follower::PathFollower;
pub use motor::{MotorController, SteeringServo, SteeringReadiness};
pub use safety::{SafetyMonitor, SafetySpeedLimit};
pub use runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent};
pub use sensor::{
    ScannerPort, ImuPort,
    StubScanner, StubImu,
};
pub use transform::{TransformTree, StampedTransform, frame};
pub use error::RobotError;
