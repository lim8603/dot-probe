//! VDA 5050 3.0.1 between the fleet and a robot: the messages, and what turns the
//! fleet's tasks into orders and a robot's reports into the fleet's terms.
//!
//! - [`messages`] - the messages as JSON types.
//! - [`order`] - one task as an order: its updates, its progress and its end.
//! - [`work`] - what the fleet asks for as actions.
//! - [`pose`] - where a person says the robot stands, as an instant action.
//! - [`report`] - a robot's state as the fleet reads one.
//! - [`facts`] - what a robot can do, from its factsheet.
//! - [`layout`] - the fleet's layout as the way an order drives.
//! - [`link`] - one robot's channel, all of the above put together.
//! - `hub` - the fleet's seat on its embedded broker, and the adapter of each robot
//!   (feature `embedded-broker`).
//!
//! The standard's schemas the tests check against are in `data/vda5050/3.0.1/`.

pub mod facts;
#[cfg(feature = "embedded-broker")]
pub mod hub;
pub mod layout;
pub mod link;
pub mod messages;
pub mod order;
pub mod pose;
pub mod report;
pub mod work;

/// The capabilities this channel **cannot** carry — VDA5050's expressiveness
/// ceiling (ADR-052 §5, ADR-051 §D2). The adapter declares them here rather
/// than the core hardcoding `if protocol == Vda5050`: a robot behind a VDA5050
/// channel cannot exercise these however its master data reads, because a
/// VDA5050 Order is a flat, linear node sequence that drops Probe's 3-tier
/// mission structure, task DAG, and order wrapper on the wire. `conduit`, the
/// full-fidelity sibling adapter, carries all three; that difference is what the
/// fleet's `recovery_policy_for` keys on.
///
/// The catalogue's [`CONDUIT_TIER`](probe_fleet_interface::capability::CONDUIT_TIER):
/// the fleet drops these from any robot that does not declare the `conduit`
/// channel (`capability::within_channel`).
pub const VDA5050_CEILING: &[&str] = probe_fleet_interface::capability::CONDUIT_TIER;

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
