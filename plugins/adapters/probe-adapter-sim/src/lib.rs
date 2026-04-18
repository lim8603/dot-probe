//! In-process simulation adapter — virtual robot implementing `RobotAdapter`.
//!
//! Create a [`SimAdapter`] with [`SimAdapterConfig`], then call
//! [`tick`](SimAdapter::tick) each simulation step to advance the virtual robot.

pub mod sim_adapter;
pub mod sim_robot;

pub use sim_adapter::{SimAdapter, SimAdapterConfig};
