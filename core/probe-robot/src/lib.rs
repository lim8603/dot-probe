//! `RobotRuntime` domain logic — state machine, kinematics, safety, path planning.
//!
//! This crate is shared by both simulation and real robots (BR-003).
//! No external I/O — pure domain logic only.

pub mod types;
pub mod state;
pub mod kinematics;
pub mod localization;
pub mod motion;
pub mod planner;
pub mod astar;
pub mod smoother;
pub mod mppi;
pub mod node_link;
pub mod motor;
pub mod port;
pub mod safety;
pub mod sensor;
pub mod runtime;
pub mod traversal;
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
    StubLocalization, StubNavigation, StubPerception,
};
pub use traversal::{TraversalGrid, TraversalConfig, TraversalLayer};
pub use astar::{AStarPlanner, AStarConfig, PlannedPath, PlanError};
pub use smoother::{PathSmoother, SmootherConfig};
pub use node_link::{
    NodeLinkFollower, NodeLinkNavigator, NodeLinkConfig,
    NodeWindow, WindowNode, LinkProgress, NodeState, TransitionMode,
};
pub use mppi::{
    MppiPlanner, MppiConfig, MppiNavigator,
    DynamicsModel, CostFn, CostContext,
    DifferentialModel, SingleSteerModel, DoubleSteerModel, MecanumModel,
    create_dynamics_model, default_costs,
};
pub use sensor::{
    ScannerPort, ImuPort,
    StubScanner, StubImu,
};
pub use error::RobotError;
