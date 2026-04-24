//! Brake Port trait — state-based command interface consumed by safety,
//! motion-control, and E-Stop code.
//!
//! TASK-089B (MS-010 Phase 1 Layer 1). Lives as a module inside
//! `probe-device` per ADR-013 Amendment 2026-04-18 (device-category Port
//! slots stay in `probe-device::{slot}` until MS-010 unified split).
//!
//! # Command model
//!
//! ```text
//! ┌─────────────────┐     set_desired_state       ┌──────────────────────┐
//! │  Safety /        │ ────────────────────────▶ │  Brake Driver          │
//! │  Motion Ctrl     │                           │  (MS-010 scope)        │
//! │                  │ ◀──── latest_telemetry ── │  writes Telemetry,     │
//! │  re-asserts      │                           │  drives coil toward    │
//! │  desired state   │                           │  desired state         │
//! └─────────────────┘                           └──────────────────────┘
//! ```
//!
//! Consumers call [`BrakePort::set_desired_state`] to declare the desired
//! end state for a brake, then re-assert periodically. The driver drives
//! the physical brake toward that state and reports the observed state in
//! [`BrakeTelemetry`]. Re-asserting the same desired state is idempotent.
//!
//! # Meaning-based API
//!
//! The command surface is **meaning-based**: consumers say
//! `desired=Engaged` or `desired=Released`, not "cut power" or "apply
//! power". Whether the hardware is fail-safe (off-브레이크,
//! spring-engaged, power-to-release) or power-engaged (on-브레이크,
//! power-to-engage) is a driver detail — the driver translates
//! `Engaged`/`Released` into whichever electrical action engages / releases
//! its specific hardware.
//!
//! This matches ISO 13849 functional-safety practice: off-브레이크 drivers
//! treat a lost connection as "caller still wants `desired=Engaged`"
//! (natural fail-safe); on-브레이크 drivers report
//! `health = Degraded` and let upstream safety policy decide. Branching
//! consumer logic on power-logic kind is an abstraction failure.
//!
//! # Scope
//!
//! TASK-089B covers only the trait surface + state contract + Stub.
//! Hardware drivers live in `plugins/devices/brake/*` (MS-010 scope). Wiring
//! E-Stop / `AlarmGrade::Critical/Emergency` onto `BrakeState::Engaged`
//! belongs to a later safety-runtime TASK.

use thiserror::Error;

use crate::types::SensorHealth;

use super::types::{BrakeCapability, BrakeId, BrakeState, BrakeTelemetry, RequestableBrakeState};

/// Command failure from [`BrakePort`] command methods.
///
/// Returned from [`set_desired_state`](BrakePort::set_desired_state) and
/// [`reset_bank`](BrakePort::reset_bank). `Ok(())` means the command was
/// *accepted* — actual physical completion is observed via
/// [`BrakeTelemetry::snapshots`] and
/// [`super::types::BrakeSnapshot::last_transition_result`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BrakeCommandError {
    /// The addressed [`BrakeId`] is not in
    /// [`BrakePort::supported_ids`].
    #[error("unknown brake id `{id}`")]
    UnknownId {
        /// Display form of the rejected id (including
        /// `MotorIntegrated(axle_idx)` and vendor `Custom` ids) — ids live
        /// in an open-ended namespace so a `&'static str` label would not
        /// always be available.
        id: String,
    },

    /// The addressed brake is in a state that cannot accept the request
    /// (e.g., a fault that the driver refuses to auto-clear, or a command
    /// during a driver reset window).
    ///
    /// Drivers that cannot pre-judge feasibility MAY accept the command
    /// (return `Ok(())`) and surface the failure later through
    /// [`super::types::TransitionResult::Rejected`] on the next telemetry
    /// frame.
    #[error("brake `{id}` cannot accept request in state {state:?}")]
    InvalidTargetState {
        /// Display form of the rejected id.
        id: String,
        /// Observed state that blocks the requested transition.
        state: BrakeState,
    },

    /// The command requires a capability that the driver has not
    /// declared. Currently raised by [`reset_bank`](BrakePort::reset_bank)
    /// when [`BrakeCapability::REMOTE_RESET`] is absent.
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

/// Read-and-command interface to a brake bank.
///
/// Implementations: device-specific drivers (MS-010), virtual bank
/// (MS-006 simulation), test stubs.
///
/// # Contract
///
/// Implementations MUST publish only telemetry frames that pass both
/// [`BrakeTelemetry::validate`] and
/// [`BrakeTelemetry::validate_for_capabilities`] against the values
/// returned from [`capabilities`](Self::capabilities) and
/// [`supported_ids`](Self::supported_ids).
///
/// Timestamps returned from consecutive
/// [`latest_telemetry`](Self::latest_telemetry) calls MUST be monotonically
/// non-decreasing — drivers enforce this by dropping or correcting
/// out-of-order samples before publish.
///
/// Command methods operate through interior mutability (`&self`): the
/// underlying driver wraps shared state in a mutex / watch channel so the
/// port can be shared across tasks without external synchronisation.
///
/// # Empty bank semantic
///
/// is represented by a port instance whose
/// [`supported_ids`](Self::supported_ids) is empty. All command methods
/// return [`BrakeCommandError::UnknownId`]; telemetry frames carry an
/// empty `snapshots` vector. Consumers MAY treat "empty `supported_ids` +
/// health `Ok`" as a positive declaration that the vehicle has no brake
/// hardware rather than an unconfigured port.
pub trait BrakePort: Send + Sync {
    /// Unique device identifier (e.g., `"brake_main"`).
    fn device_id(&self) -> &str;

    /// Capability flags — what the bank supports / reports. Consumers
    /// check this once at initialization.
    fn capabilities(&self) -> BrakeCapability;

    /// Which brake ids this bank controls. Every id returned here MUST
    /// appear exactly once in [`BrakeTelemetry::snapshots`] on every
    /// published frame.
    fn supported_ids(&self) -> &[BrakeId];

    /// Nominal telemetry update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Latest telemetry frame. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned frame has already passed
    /// [`BrakeTelemetry::validate`] and
    /// [`BrakeTelemetry::validate_for_capabilities`].
    fn latest_telemetry(&self) -> Option<&BrakeTelemetry>;

    /// Current health/freshness status (sensor-level — distinct from
    /// bank-level [`BrakeTelemetry::protection_flags`]).
    fn health(&self) -> SensorHealth;

    /// Declare the desired physical state for one brake in the bank.
    ///
    /// State-based command: calling this with the same arguments
    /// repeatedly is idempotent. Consumers SHOULD re-assert periodically
    /// (e.g., every safety loop tick) so a transient driver reset cannot
    /// leave the bank in the wrong state silently.
    ///
    /// The driver is responsible for translating `Engaged`/`Released` into
    /// whichever electrical action engages / releases the specific
    /// hardware — consumer logic MUST NOT branch on power-logic kind.
    ///
    /// # Errors
    ///
    /// - [`BrakeCommandError::UnknownId`] — `id` is not in
    ///   [`supported_ids`](Self::supported_ids).
    /// - [`BrakeCommandError::InvalidTargetState`] — driver rejects the
    ///   request outright. Drivers MAY defer the rejection to the next
    ///   telemetry frame via
    ///   [`super::types::TransitionResult::Rejected`] instead.
    /// - [`BrakeCommandError::PortUnavailable`] — driver is not ready to
    ///   accept commands.
    fn set_desired_state(
        &self,
        id: BrakeId,
        state: RequestableBrakeState,
    ) -> Result<(), BrakeCommandError>;

    /// Currently declared desired state for one brake, or `None` when the
    /// id is not supported or no desired state has been set since driver
    /// init.
    fn desired_state(&self, id: BrakeId) -> Option<RequestableBrakeState>;

    /// Clear a [`BrakeState::Fault`] back to [`BrakeState::Engaged`] via a
    /// driver-supported remote reset.
    ///
    /// The default implementation always returns
    /// [`BrakeCommandError::CapabilityMissing`] for `REMOTE_RESET`.
    /// Drivers that support remote reset MUST declare
    /// [`BrakeCapability::REMOTE_RESET`] AND override this method.
    ///
    /// # Errors
    ///
    /// - [`BrakeCommandError::CapabilityMissing`] — driver does not
    ///   declare `REMOTE_RESET` (default behaviour).
    /// - [`BrakeCommandError::PortUnavailable`] — driver is not ready to
    ///   accept commands.
    fn reset_bank(&self) -> Result<(), BrakeCommandError> {
        Err(BrakeCommandError::CapabilityMissing {
            capability: "REMOTE_RESET",
        })
    }
}
