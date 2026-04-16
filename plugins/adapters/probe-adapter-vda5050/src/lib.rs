//! VDA5050 3.0 domain types and Probe mapping layer.
//!
//! This crate defines VDA5050 message structures and bidirectional
//! converters between Probe internal types (`TaskSpec`, `RobotStateUpdated`)
//! and VDA5050 protocol messages (`order`, `state`, `instantActions`).
//!
//! **Draft (MS-002):** No MQTT I/O — actual publishing lives in `servers/`.

pub mod types;
pub mod mapper;
pub mod error;

pub use types::{
    Vda5050Header, Vda5050Order, Vda5050State, Vda5050InstantActions, Vda5050Connection,
    Vda5050Node, Vda5050Edge, Vda5050Action, NodePosition, AgvPosition,
    OperatingMode, ActionStatus, ActionState, BlockingType, ConnectionState,
    BatteryState, Velocity, build_topic,
};
pub use mapper::{
    task_spec_to_order, interrupt_to_instant_actions,
    state_to_robot_state_updated, operating_mode_to_vda5050, operating_mode_from_vda5050,
    action_state_to_task_event,
};
pub use error::Vda5050AdapterError;
