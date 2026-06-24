//! `FleetInterfacePort` **test stub** — a lightweight in-process fake robot for
//! fast contract tests. This is **not the simulator** (ADR-017): the real
//! simulator runs the actual robot domain code with virtual devices.
//!
//! Create a [`SimAdapter`] with [`SimAdapterConfig`], then call
//! [`tick`](SimAdapter::tick) each simulation step to advance the virtual robot.

pub mod sim_adapter;
pub mod sim_robot;

pub use sim_adapter::{SimAdapter, SimAdapterConfig};
