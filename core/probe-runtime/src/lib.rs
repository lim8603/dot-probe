//! Process architecture for Probe robot runtime.
//!
//! Wraps [`probe_robot::RobotRuntime`] in a multi-threaded architecture:
//!
//! - **SafetyThread** (10 ms, RT-high): independent safety monitoring, E-Stop.
//! - **ControlThread** (20 ms, RT-mid): tick loop — reads latest algorithm
//!   outputs via `watch` channels, drives motor commands.
//! - **AlgorithmThreads**: one per [`AlgorithmPort`](probe_robot::port) plugin
//!   (localization, navigation, perception), each at its own cadence.
//! - **AsyncBridge** (tokio): command ingress, event/state broadcast.
//! - **Supervisor** (tokio task): heartbeat monitoring, panic recovery.
//!
//! # No I/O in domain logic
//!
//! `probe-robot` remains pure domain logic. This crate adds only the
//! threading, channel, and lifecycle infrastructure.

pub mod thread;
pub mod safety_thread;
pub mod control_thread;
pub mod async_bridge;
pub mod supervisor;
pub mod process;
pub mod error;

// Convenience re-exports for the most commonly used types.
pub use process::{RobotProcess, RobotProcessConfig};
pub use error::RuntimeError;
pub use async_bridge::AsyncHandle;
pub use control_thread::ControlCommand;
