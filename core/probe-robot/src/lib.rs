//! `RobotRuntime` domain logic: state machine, kinematics, safety, motion control.
//!
//! The same crate drives simulated and real robots. No external I/O; pure domain logic
//! only.
//!
//! Algorithm port traits (`LocalizationPort`, `NavigationPort`, `PerceptionPort`) live
//! in their own `ports/probe-{slot}/` crates and implementations under
//! `plugins/strategies/{slot}s/probe-{slot}-{name}/` (ADR-013). This crate holds the
//! domain model and the common control skeleton only.

// Tests may sleep and lock; the real-time bans in clippy.toml cover production code.
#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]

pub mod admission;
pub mod alarm;
pub mod battery_temperature;
pub mod blocked;
pub mod charge_progress;
pub mod corners;
pub mod curve;
pub mod drive;
pub mod envelope;
pub mod error;
pub mod field_outline;
pub mod field_set;
pub mod field_sizing;
pub mod fleet_alarms;
pub mod health;
pub mod kinematics;
pub mod mapping;
pub mod motion;
pub mod motor;
pub mod odometry;
pub mod path_follower;
pub mod pause;
pub mod payload_limits;
pub mod power_envelope;
pub mod runtime;
pub mod safety;
pub mod self_check;
pub mod snapshot;
pub mod start_warning;
pub mod state;
pub mod steer_check;
pub mod system_reset;
pub mod transform;
pub mod types;
pub mod vibration_band;

pub use admission::Refusal;
pub use alarm::{
    ActiveAlarms, AlarmCategory, AlarmCode, AlarmFilter, AlarmSpec, AlarmTable, Pause, StopMode,
};
pub use battery_temperature::BatteryTemperatureLimits;
pub use charge_progress::{ChargeProgressConfig, ChargeProgressFault, ChargeProgressMonitor};
pub use curve::{LegCurve, LegCurveError, OnCurve};
pub use drive::{
    Grip, HandOnWheels, LaggingDrive, SteerFault, SteerFaultDrive, SteerSwitch, SteerSwitches,
    SwitchInput, VirtualDrive, WheelDrive,
};
pub use envelope::MotionEnvelope;
pub use error::RobotError;
pub use field_outline::{Body, FieldPiece, SetOutline, set_outline};
pub use field_set::{
    FieldSet, FieldSetConfig, FieldSetError, FieldSetSelector, FieldSetSpec, Situation, SpeedGuard,
    WorkStage,
};
pub use field_sizing::{FieldSizing, SizingError, WarningPlan};
pub use health::{ChargeDemand, HealthDemand, ServiceDemand, SocThresholds, ThermalDemand};
pub use kinematics::{
    DifferentialFK, DoubleSteerFK, ForwardKinematics, MecanumFK, SingleSteerFK,
    create_forward_kinematics, delta_theta, normalize_angle,
};
pub use mapping::{
    InterlockViolation, bms_protection_to_grade, check_interlocks, contactor_protection_to_grade,
    contactor_state_to_grade, is_expected_charging_interlock, raise_bms_alarms,
    raise_contactor_alarms, raise_field_alarms, raise_interlock_alarms,
};
pub use motion::{VelocityShaper, apply_arrival_limit, arrival_speed_limit};
pub use motor::{MotorController, SteeringReadiness, SteeringServo};
pub use odometry::OdometryEngine;
pub use path_follower::{LegDeviation, LegFault, LegTuning, PathFault, PathFollower};
pub use power_envelope::{
    DEFAULT_AMPERES_PER_MPS2, DEFAULT_MAX_ANGULAR_ACCEL, DEFAULT_MAX_LINEAR_ACCEL, DerateTable,
    PowerEnvelope, PowerEnvelopeConfig,
};
pub use probe_device::bms::{BmsProtectionFlags, ChargeState};
pub use probe_device::contactor::ContactorState;
pub use probe_device::{ImuPort, ScannerPort, StubImu, StubScanner};
pub use runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent, StopCause};
pub use safety::{SafetyMonitor, SafetySpeedLimit};
pub use self_check::{CheckItem, CheckOccasion, CheckStep, DeviceSet, SelfCheck, StepState};
pub use snapshot::{BatteryStatus, ContactorBankStatus, ProtectiveFieldStatus};
pub use start_warning::{StartWarning, StartWarningConfig};
pub use state::{RobotFaultState, RobotModeState, RobotRunState};
pub use transform::{StampedTransform, TransformTree, frame};
pub use types::{
    AlarmGrade, Attitude, CameraIntrinsics, DepthImage, DoubleSteerMode, DriveMethod, DriveProfile,
    GridMetadata, ImuCapability, ImuData, KinematicsModel, LaserScan2D, Leg, Load,
    LocalizationStrategy, ObstaclePoint, Point3D, PointCloud3D, Pose, RobotVelocity,
    SafetyFieldStatus, ScanData, ScannerType, SensorHealth, SensorStatus, TransferSide,
    VelocityCommand, Waypoint, WheelVelocities, traversal_cost,
};
