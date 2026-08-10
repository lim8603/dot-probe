//! VDA5050 3.0 domain types and Probe mapping layer.
//!
//! This crate defines VDA5050 message structures and bidirectional
//! converters between Probe internal types (`TaskSpec`, `RobotStateUpdated`)
//! and VDA5050 protocol messages (`order`, `state`, `instantActions`).
//!
//! **Draft (MS-002):** No MQTT I/O — actual publishing lives in `servers/`.

pub mod error;
pub mod mapper;
pub mod types;

pub use error::Vda5050AdapterError;
pub use mapper::{
    action_state_to_task_event, estop_release_from_vda5050, fault_from_vda5050,
    interrupt_to_instant_actions, operating_mode_from_vda5050, operating_mode_to_vda5050,
    run_state_from_vda5050, run_state_to_vda5050_driving, safety_state_to_vda5050,
    state_to_robot_state_updated, task_spec_to_order,
};
pub use types::{
    ActionState, ActionStatus, ActiveEmergencyStop, AgvPosition, BatteryState, BlockingType,
    ConnectionState, NodePosition, OperatingMode, SafetyState, Vda5050Action, Vda5050Connection,
    Vda5050Edge, Vda5050Header, Vda5050InstantActions, Vda5050Node, Vda5050Order, Vda5050State,
    Velocity, build_topic,
};
