//! Process architecture for Probe robot runtime.
//!
//! Wraps [`probe_robot::RobotRuntime`] in a multi-threaded architecture:
//!
//! - **`SafetyThread`** (10 ms, RT-high): independent safety monitoring, E-Stop.
//! - **`ControlThread`** (20 ms, RT-mid): tick loop — reads latest algorithm
//!   outputs via `watch` channels, drives motor commands.
//! - **Algorithm threads**: one per algorithm port (localization, navigation,
//!   perception), each at the cadence its plugin reports.
//! - **`AsyncBridge`** (tokio): command ingress, event/state broadcast.
//! - **Supervisor** (tokio task): heartbeat monitoring; shuts the process down
//!   when a thread stalls.
//!
//! # No I/O in domain logic
//!
//! `probe-robot` remains pure domain logic. This crate adds only the
//! threading, channel, and lifecycle infrastructure.

// Tests may sleep and lock; the real-time bans in clippy.toml cover production code.
#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]

/// Tests run every real-time loop under the allocation guard, so a heap call in
/// a guarded cycle aborts the test binary (ADR-078 P4).
#[cfg(test)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

pub mod async_bridge;
pub mod attachment_runtime;
pub mod batch_task;
pub mod brake_binding;
pub mod config;
pub(crate) mod contactor_binding;
pub mod control_runtime;
pub mod control_thread;
pub mod device_manager;
pub mod device_task;
pub mod error;
pub mod exchange;
pub mod fieldbus;
pub mod host_clock;
pub mod identifier_reader;
pub mod imu_feed;
pub mod joystick_thread;
pub mod judged_by;
pub mod maintenance;
pub mod model_settings;
pub mod payload_sensor;
pub mod pio_binding;
mod pose_follow;
pub mod process;
pub mod realtime;
pub mod recording;
pub mod safety_thread;
pub mod supervisor;
pub mod tally;
pub mod teleop;
pub mod teleop_interlock;
pub mod thread;
pub mod write_turn;
pub use probe_clock::tick_stats;

pub use async_bridge::{AsyncHandle, ControlSender, SwitchFitted};
pub use attachment_runtime::{
    Answered, AttachmentCommand, AttachmentEnds, AttachmentProfile, AttachmentRuntime,
    AttachmentRuntimeConfig, AttachmentRuntimeHandle, DirectActuator, LiftActuator,
    SharedRuntimeMode,
};
pub use config::{
    AfterChargeCheck, AlgoChoice, AlgorithmsSection, AttachmentSection, BehaviorCheckSection,
    ConfigError, DeviceSection, ModelConfig, RobotSection, SimulationLevel, SimulationSection,
    StartPose, SteerFaultKind, SteerFaultSection,
};
pub use contactor_binding::ChargeContactor;
pub use control_runtime::{ControlRuntime, RuntimeMode};
pub use control_thread::{ControlCommand, SystemResetConfig};
pub use device_manager::DeviceManager;
pub use device_task::DeviceState;
pub use error::RuntimeError;
pub use identifier_reader::{IdentifierReader, ReadOutcome};
pub use joystick_thread::{
    JoystickCommand, JoystickReader, JoystickThreadConfig, JoystickThreadHandle, JoystickWriter,
    SharedJoystickState, joystick_channel,
};
pub use judged_by::{Judge, Judged, JudgedBy};
pub use maintenance::{MaintenanceConfig, MaintenanceHandle};
pub use payload_sensor::PayloadReading;
pub use process::{DeviceBoot, RobotProcess, RobotProcessConfig};
pub use recording::{RecordingConfig, RecordingHandle};
pub use safety_thread::{BootVerdict, DataStore, PowerRail};
pub use teleop::{
    AttachmentAction, AxisBinding, AxisSource, DriveBinding, DriveCommand, KinematicsKind,
    PermissiveInterlock, TeleopBinding, TeleopCommand, TeleopInterlock, TeleopMode,
};
pub use teleop_interlock::{AttachmentInterlock, AttachmentSnapshot};
