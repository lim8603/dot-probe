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

pub mod async_bridge;
pub mod attachment_runtime;
pub mod batch_task;
pub mod brake_binding;
pub mod config;
pub mod control_runtime;
pub mod control_thread;
pub mod device_manager;
pub mod device_task;
pub mod error;
pub mod exchange;
pub mod joystick_thread;
pub mod maintenance;
pub mod process;
pub mod realtime;
pub mod recording;
pub mod safety_thread;
pub mod supervisor;
pub mod teleop;
pub mod teleop_interlock;
pub mod thread;

pub use async_bridge::AsyncHandle;
pub use attachment_runtime::{
    AttachmentCommand, AttachmentProfile, AttachmentRuntime, AttachmentRuntimeConfig,
    AttachmentRuntimeHandle, DirectActuator, LiftActuator, SharedRuntimeMode,
};
pub use brake_binding::BrakeBinding;
pub use config::{
    AlgoChoice, AlgorithmsSection, AttachmentSection, ConfigError, DeviceSection, ModelConfig,
    RobotSection,
};
pub use control_runtime::{ControlRuntime, RuntimeMode};
pub use control_thread::ControlCommand;
pub use device_manager::DeviceManager;
pub use device_task::DeviceState;
pub use error::RuntimeError;
pub use joystick_thread::{
    JoystickCommand, JoystickReader, JoystickThreadConfig, JoystickThreadHandle, JoystickWriter,
    SharedJoystickState, joystick_channel,
};
pub use maintenance::{MaintenanceConfig, MaintenanceHandle};
pub use process::{RobotProcess, RobotProcessConfig};
pub use recording::{RecordingConfig, RecordingHandle};
pub use teleop::{
    AttachmentAction, AxisBinding, AxisSource, DriveBinding, DriveCommand, KinematicsKind,
    PermissiveInterlock, TeleopBinding, TeleopCommand, TeleopInterlock, TeleopMode,
};
pub use teleop_interlock::{AttachmentInterlock, AttachmentSnapshot};
