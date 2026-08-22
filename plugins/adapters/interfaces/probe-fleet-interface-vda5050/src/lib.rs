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

/// The capabilities this channel **cannot** carry — VDA5050's expressiveness
/// ceiling (ADR-052 §5, ADR-051 §D2). The adapter declares them here rather
/// than the core hardcoding `if protocol == Vda5050`: a robot behind a VDA5050
/// channel cannot exercise these however its master data reads, because a
/// VDA5050 Order is a flat, linear node sequence that drops Probe's 3-tier
/// mission structure, task DAG, and order wrapper on the wire. `conduit`, the
/// full-fidelity sibling adapter, carries all three; that difference is what
/// [`recovery_policy_for`] keys on.
///
/// Phase 0 declares the ceiling; enforcement (the matcher gating rich features
/// on the capability) is Phase 2 — for now nothing reads this.
///
/// [`recovery_policy_for`]: probe_fleet_interface
pub const VDA5050_CEILING: &[&str] = &[
    probe_fleet_interface::capability::FULL_FIDELITY_STATE,
    probe_fleet_interface::capability::DAG_EXECUTION,
    probe_fleet_interface::capability::MULTI_ROBOT_COUPLING,
];

#[cfg(test)]
mod ceiling_tests {
    use super::VDA5050_CEILING;
    use probe_fleet_interface::capability::{self, Subject};

    #[test]
    fn ceiling_names_only_real_catalogued_capabilities() {
        // The ceiling must reference the shared vocabulary, not stray strings —
        // a typo here would silently exclude nothing.
        for id in VDA5050_CEILING {
            assert!(
                capability::is_declarable(id, Subject::Robot),
                "{id} in VDA5050_CEILING is not a catalogued robot capability"
            );
        }
    }

    #[test]
    fn full_fidelity_state_is_on_the_ceiling() {
        // The one recovery_policy_for keys on: VDA5050 must not carry it.
        assert!(VDA5050_CEILING.contains(&capability::FULL_FIDELITY_STATE));
    }
}
