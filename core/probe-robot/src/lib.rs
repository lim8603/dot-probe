//! `RobotRuntime` domain logic — state machine, kinematics, safety, port traits.
//!
//! This crate is shared by both simulation and real robots (BR-003).
//! No external I/O — pure domain logic only.
//!
//! Per ADR-006, algorithm implementations (A*, MPPI, traversal, etc.) live in
//! separate crates under `algorithms/`. This crate contains only port traits
//! and shared domain types.

pub mod types;
pub mod state;
pub mod kinematics;
pub mod localization;
pub mod motion;
pub mod planner;
pub mod motor;
pub mod port;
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
pub use localization::LocalizationEngine;
pub use planner::PathPlanner;
pub use motor::{MotorController, SteeringServo, SteeringReadiness};
pub use safety::{SafetyMonitor, SafetySpeedLimit};
pub use runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent};
pub use port::{
    LocalizationPort, NavigationPort, PerceptionPort,
    LocalizationEstimate, NavigationOutput, PerceptionOutput,
    LocalizationInput, NavigationInput, PerceptionInput,
    PoseQuality,
    StubLocalization, StubNavigation, StubPerception,
};
pub use sensor::{
    ScannerPort, ImuPort,
    StubScanner, StubImu,
};
pub use transform::{TransformTree, StampedTransform, frame};
pub use error::RobotError;
