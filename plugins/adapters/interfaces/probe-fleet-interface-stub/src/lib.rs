//! `FleetInterfacePort` **test stub** — a lightweight in-process fake robot for
//! fast contract tests. This is **not the simulator** (ADR-017): the real
//! simulator runs the actual robot domain code with virtual devices.
//!
//! Create a [`StubAdapter`] with [`StubAdapterConfig`], then call
//! [`tick`](StubAdapter::tick) each simulation step to advance the virtual robot.

pub mod stub_adapter;
pub mod stub_robot;

pub use stub_adapter::{StubAdapter, StubAdapterConfig};
