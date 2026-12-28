//! Contactor Port trait — state-based command interface consumed by
//! safety, energy-path control, and charge-sequencing algorithms.
//!
//! # Command model
//!
//! ```text
//! ┌──────────────────┐     set_desired_state      ┌────────────────────────┐
//! │  Safety /        │ ─────────────────────────▶ │  Contactor Driver      │
//! │  Charge Ctrl     │                            │  writes Telemetry,     │
//! │                  │ ◀──── latest_telemetry ─── │  drives relays toward  │
//! │  re-asserts      │                            │  desired state         │
//! │  desired state   │                            │                        │
//! └──────────────────┘                            └────────────────────────┘
//! ```
//!
//! Consumers call [`ContactorPort::set_desired_state`] to declare the
//! desired end state for a contactor, then re-assert periodically. The
//! driver drives the physical relay toward that state and reports the
//! observed state in [`ContactorTelemetry`]. Re-asserting the same
//! desired state is idempotent.
//!
//! This model matches ISO 13849 functional-safety practice for relay
//! control — edge-triggered close / open commands are error-prone because
//! a missed edge silently leaves the contactor in the wrong state.
//!
//! # Scope
//!
//! This module holds the trait surface and the state contract. Hardware
//! drivers are plugins under `plugins/devices/`. Interlock policy (`SoC`
//! gating, BMS ↔ Safety bridge) belongs upstream.

use thiserror::Error;

use crate::device_info::DeviceInfo;

use super::types::{
    ContactorCapability, ContactorId, ContactorState, ContactorTelemetry, RequestableState,
};

/// Command failure from [`ContactorPort`] command methods.
///
/// Returned from [`set_desired_state`](ContactorPort::set_desired_state)
/// and [`reset_bank`](ContactorPort::reset_bank). `Ok(())` means the
/// command was *accepted* — actual physical completion is observed via
/// [`ContactorTelemetry::snapshots`] and
/// [`super::types::ContactorSnapshot::last_transition_result`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ContactorCommandError {
    /// The addressed [`ContactorId`] is not in
    /// [`ContactorPort::supported_ids`].
    #[error("unknown contactor id `{id}`")]
    UnknownId {
        /// Display form of the rejected id (including vendor `Custom`
        /// ids) — ids live in an open-ended namespace so a `&'static str`
        /// label would not always be available.
        id: String,
    },

    /// The addressed contactor is in a state that cannot accept the
    /// request (e.g., close request to a [`ContactorState::Welded`]
    /// contactor that is already fused closed, or a request for
    /// [`RequestableState::Closed`] while
    /// [`ContactorCapability::PRECHARGE`] is missing on an id that
    /// requires it).
    ///
    /// Drivers that cannot pre-judge feasibility MAY accept the command
    /// (return `Ok(())`) and surface the failure later through
    /// [`super::types::TransitionResult::Rejected`] on the next telemetry
    /// frame.
    #[error("contactor `{id}` cannot accept request in state {state:?}")]
    InvalidTargetState {
        /// Display form of the rejected id.
        id: String,
        /// Observed state that blocks the requested transition.
        state: ContactorState,
    },

    /// The command requires a capability that the driver has not
    /// declared. Currently raised by
    /// [`reset_bank`](ContactorPort::reset_bank) when
    /// [`ContactorCapability::REMOTE_RESET`] is absent.
    #[error("command requires capability {capability} which is not declared")]
    CapabilityMissing {
        /// Name of the missing capability constant.
        capability: &'static str,
    },

    /// Port is temporarily unable to accept commands (driver still
    /// connecting, bus silent, reset in progress). Consumers MAY retry
    /// after the driver reports renewed health.
    #[error("port is currently unavailable: {reason}")]
    PortUnavailable {
        /// Driver-supplied reason — matched human-readable, not parsed.
        reason: String,
    },
}

/// Read-and-command interface to a contactor (power-relay) bank.
///
/// Implementations: device-specific drivers, a virtual bank for
/// simulation, and test stubs.
///
/// # Contract
///
/// Implementations MUST publish only telemetry frames that pass both
/// [`ContactorTelemetry::validate`] and
/// [`ContactorTelemetry::validate_for_capabilities`] against the values
/// returned from [`capabilities`](Self::capabilities) and
/// [`supported_ids`](Self::supported_ids).
///
/// Timestamps returned from consecutive
/// [`latest_telemetry`](Self::latest_telemetry) calls MUST be
/// monotonically non-decreasing — drivers enforce this by dropping or
/// correcting out-of-order samples before publish.
///
/// Command methods take `&mut self`: the driver belongs to its device
/// thread, which stages a command for the cycle's next write. Other threads
/// reach the bank through that thread, never through a shared driver, so a
/// driver keeps no lock of its own.
///
/// # A main contactor the PLC closes
///
/// On a robot whose main contactor is wired into the hardware safety relays,
/// the PLC closes it, running the precharge itself, and the hardware safety
/// circuit opens it. The robot never closes it: a command for
/// [`ContactorId::Main`] there is a request to the PLC. `Open` asks it to cut
/// the drive's power; `Closed` withdraws that request and leaves closing to
/// the PLC's own sequence, which on a real robot starts from a person
/// pressing the reset button. See ADR-079.
pub trait ContactorPort: DeviceInfo {
    /// Capability flags — what the bank supports / reports. Consumers
    /// check this once at initialization.
    fn capabilities(&self) -> ContactorCapability;

    /// Which contactor ids this bank controls. Every id returned here
    /// MUST appear exactly once in
    /// [`ContactorTelemetry::snapshots`] on every published frame.
    fn supported_ids(&self) -> &[ContactorId];

    /// Latest telemetry frame. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned frame has already passed
    /// [`ContactorTelemetry::validate`] and
    /// [`ContactorTelemetry::validate_for_capabilities`].
    fn latest_telemetry(&self) -> Option<&ContactorTelemetry>;

    /// Declare the desired physical state for one contactor in the bank.
    ///
    /// State-based command: calling this with the same arguments
    /// repeatedly is idempotent. Consumers SHOULD re-assert periodically
    /// (e.g., every safety loop tick) so a transient driver reset cannot
    /// leave the bank in the wrong state silently.
    ///
    /// # Errors
    ///
    /// - [`ContactorCommandError::UnknownId`] — `id` is not in
    ///   [`supported_ids`](Self::supported_ids).
    /// - [`ContactorCommandError::InvalidTargetState`] — driver rejects
    ///   the request outright (e.g., close requested on a welded
    ///   contactor). Drivers MAY defer the rejection to the next
    ///   telemetry frame via
    ///   [`super::types::TransitionResult::Rejected`] instead.
    /// - [`ContactorCommandError::PortUnavailable`] — driver is not
    ///   ready to accept commands.
    fn set_desired_state(
        &mut self,
        id: ContactorId,
        state: RequestableState,
    ) -> Result<(), ContactorCommandError>;

    /// Currently declared desired state for one contactor, or `None`
    /// when the id is not supported or no desired state has been set
    /// since driver init.
    fn desired_state(&self, id: ContactorId) -> Option<RequestableState>;

    /// Clear a [`ContactorState::Fault`] back to
    /// [`ContactorState::Open`] via a driver-supported remote reset.
    ///
    /// The default implementation always returns
    /// [`ContactorCommandError::CapabilityMissing`] for `REMOTE_RESET`.
    /// Drivers that support remote reset MUST declare
    /// [`ContactorCapability::REMOTE_RESET`] AND override this method.
    ///
    /// Reset has no effect on contactors in
    /// [`ContactorState::Welded`] — welded contacts are terminal from
    /// the consumer's view and require hardware intervention.
    ///
    /// # Errors
    ///
    /// - [`ContactorCommandError::CapabilityMissing`] — driver does not
    ///   declare `REMOTE_RESET` (default behaviour).
    /// - [`ContactorCommandError::PortUnavailable`] — driver is not
    ///   ready to accept commands.
    fn reset_bank(&mut self) -> Result<(), ContactorCommandError> {
        Err(ContactorCommandError::CapabilityMissing {
            capability: "REMOTE_RESET",
        })
    }
}
