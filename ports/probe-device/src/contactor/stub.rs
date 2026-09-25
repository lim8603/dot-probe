//! Stub contactor bank for unit tests and simulation.
//!
//! # Pattern
//!
//! Mirrors the BMS stub pattern: telemetry is injected externally via
//! `&mut self` methods ([`set_telemetry`](StubContactorBank::set_telemetry),
//! [`try_set_telemetry`](StubContactorBank::try_set_telemetry)) while the
//! trait-level command API
//! ([`set_desired_state`](ContactorPort::set_desired_state)) uses interior
//! mutability (`Mutex`) to satisfy the `&self` trait signature.
//! Consumers treat the stub as a `Box<dyn ContactorPort>`; the mutex
//! boundary is hidden from them.
//!
//! # Scope
//!
//! The stub does **NOT** auto-advance physical state on command — call
//! `set_desired_state(Main, Closed)` and the `Main` snapshot in cached
//! telemetry stays `Open` until the test supplies a new frame. This
//! keeps the stub predictable and test-deterministic. Fault injection
//! helpers ([`inject_weld`](StubContactorBank::inject_weld),
//! [`inject_fault`](StubContactorBank::inject_fault)) mutate the cached
//! telemetry for scenario setup.

use std::collections::HashMap;
use std::sync::Mutex;

use thiserror::Error;

use crate::device_info::DeviceInfo;
use crate::error::{ValidationError, ensure_non_decreasing};
use crate::types::SensorHealth;

use super::port::{ContactorCommandError, ContactorPort};
use super::types::{
    ContactorCapability, ContactorId, ContactorProtectionFlags, ContactorSnapshot, ContactorState,
    ContactorTelemetry, RequestableState, TransitionResult,
};

/// Error raised by [`StubContactorBank`] test-setup helpers.
///
/// Distinct from [`ContactorCommandError`] because these errors indicate
/// incorrect *test harness* usage (e.g., injecting a fault before any
/// telemetry is cached), not a production driver condition.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum StubInjectionError {
    /// No telemetry frame has been cached yet — call
    /// [`StubContactorBank::try_set_telemetry`] before injecting.
    #[error("no telemetry cached — call try_set_telemetry() first")]
    NoTelemetryCached,
    /// The requested [`ContactorId`] is not in `supported_ids`.
    #[error("contactor id is not in supported_ids")]
    UnsupportedId,
}

/// Stub contactor bank — returns configurable static telemetry and
/// records command state for round-trip verification.
#[derive(Debug)]
pub struct StubContactorBank {
    id: String,
    capabilities: ContactorCapability,
    supported_ids: Vec<ContactorId>,
    rate_hz: f64,
    telemetry: Option<ContactorTelemetry>,
    health: SensorHealth,
    command_state: Mutex<CommandState>,
}

#[derive(Debug, Default)]
struct CommandState {
    desired: HashMap<ContactorId, RequestableState>,
}

impl StubContactorBank {
    /// Create a stub with no initial telemetry and an empty desired-state
    /// map.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: ContactorCapability,
        supported_ids: impl Into<Vec<ContactorId>>,
        rate_hz: f64,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities,
            supported_ids: supported_ids.into(),
            rate_hz,
            telemetry: None,
            health: SensorHealth::ok(0),
            command_state: Mutex::new(CommandState::default()),
        }
    }

    fn published_ms(&self) -> Option<u64> {
        self.telemetry.as_ref().map(|t| t.timestamp_ms)
    }

    /// Inject a telemetry frame and refresh health to `Ok` (test-setup
    /// path).
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `telemetry` violates the validation
    /// contract for the stub's declared capabilities or is older than the
    /// published frame. In release builds the frame is stored as-is —
    /// callers that want the check in release should call
    /// [`try_set_telemetry`](Self::try_set_telemetry) instead.
    pub fn set_telemetry(&mut self, telemetry: ContactorTelemetry) {
        debug_assert!(
            telemetry.validate().is_ok(),
            "StubContactorBank `{}`: telemetry failed structural validation: {:?}",
            self.id,
            telemetry.validate(),
        );
        debug_assert!(
            telemetry
                .validate_for_capabilities(self.capabilities, &self.supported_ids)
                .is_ok(),
            "StubContactorBank `{}`: telemetry violates capability contract: {:?}",
            self.id,
            telemetry.validate_for_capabilities(self.capabilities, &self.supported_ids),
        );
        debug_assert!(
            ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms).is_ok(),
            "StubContactorBank `{}`: timestamp regression: {:?}",
            self.id,
            ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms),
        );
        self.health = SensorHealth::ok(telemetry.timestamp_ms);
        self.telemetry = Some(telemetry);
    }

    /// Fallible variant of [`set_telemetry`](Self::set_telemetry).
    ///
    /// Returns the validation error instead of panicking.
    ///
    /// # Errors
    ///
    /// Returns the first validation failure — either structural
    /// ([`ContactorTelemetry::validate`]) or contractual
    /// ([`ContactorTelemetry::validate_for_capabilities`]) — or
    /// [`ValidationError::TimestampRegression`] when the frame is older
    /// than the published one.
    pub fn try_set_telemetry(
        &mut self,
        telemetry: ContactorTelemetry,
    ) -> Result<(), ValidationError> {
        telemetry.validate()?;
        telemetry.validate_for_capabilities(self.capabilities, &self.supported_ids)?;
        ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms)?;
        self.health = SensorHealth::ok(telemetry.timestamp_ms);
        self.telemetry = Some(telemetry);
        Ok(())
    }

    /// Override health status — useful for simulating staleness or
    /// errors in tests.
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Drop cached telemetry and clear the desired-state map — simulates
    /// a device disconnection / driver reset.
    pub fn clear(&mut self) {
        self.telemetry = None;
        if let Ok(mut s) = self.command_state.lock() {
            s.desired.clear();
        }
    }

    /// Force one contactor into [`ContactorState::Welded`] in the cached
    /// telemetry frame and set
    /// [`ContactorProtectionFlags::WELD_DETECTED`].
    ///
    /// # Errors
    ///
    /// - [`StubInjectionError::NoTelemetryCached`] — no telemetry has
    ///   been injected yet.
    /// - [`StubInjectionError::UnsupportedId`] — `id` is not in the
    ///   stub's `supported_ids`.
    pub fn inject_weld(&mut self, id: ContactorId) -> Result<(), StubInjectionError> {
        let t = self
            .telemetry
            .as_mut()
            .ok_or(StubInjectionError::NoTelemetryCached)?;
        let snap = t
            .snapshots
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or(StubInjectionError::UnsupportedId)?;
        snap.state = ContactorState::Welded;
        snap.last_transition_result = Some(TransitionResult::Rejected);
        t.protection_flags = t.protection_flags | ContactorProtectionFlags::WELD_DETECTED;
        Ok(())
    }

    /// OR the specified protection flags into the cached telemetry
    /// frame.
    ///
    /// # Errors
    ///
    /// Returns [`StubInjectionError::NoTelemetryCached`] when no
    /// telemetry has been injected yet.
    pub fn inject_fault(
        &mut self,
        flags: ContactorProtectionFlags,
    ) -> Result<(), StubInjectionError> {
        let t = self
            .telemetry
            .as_mut()
            .ok_or(StubInjectionError::NoTelemetryCached)?;
        t.protection_flags = t.protection_flags | flags;
        Ok(())
    }

    /// Convenience constructor — produce an idle "all open, no faults"
    /// telemetry frame sized to the supplied capabilities and
    /// `supported_ids`. Capability-gated fields are populated with
    /// nominal values (0 mA coil current, 25 °C, 24 V supply) or left
    /// `None`.
    #[must_use]
    pub fn idle_frame(
        capabilities: ContactorCapability,
        supported_ids: &[ContactorId],
        timestamp_ms: u64,
    ) -> ContactorTelemetry {
        let snapshots = supported_ids
            .iter()
            .map(|&id| ContactorSnapshot {
                id,
                state: ContactorState::Open,
                coil_current_ma: capabilities
                    .contains(ContactorCapability::COIL_CURRENT_MONITOR)
                    .then_some(0.0),
                coil_temperature_c: capabilities
                    .contains(ContactorCapability::COIL_TEMPERATURE)
                    .then_some(25.0),
                aux_feedback_matches: capabilities
                    .contains(ContactorCapability::AUX_FEEDBACK)
                    .then_some(true),
                cycle_count: capabilities
                    .contains(ContactorCapability::CYCLE_COUNTING)
                    .then_some(0),
                last_transition_result: None,
            })
            .collect();

        ContactorTelemetry {
            timestamp_ms,
            snapshots,
            protection_flags: ContactorProtectionFlags::empty(),
            controller_temperature_c: capabilities
                .contains(ContactorCapability::CONTROLLER_TEMPERATURE)
                .then_some(25.0),
            controller_supply_voltage_v: capabilities
                .contains(ContactorCapability::SUPPLY_VOLTAGE_MONITOR)
                .then_some(24.0),
            estop_asserted: capabilities
                .contains(ContactorCapability::EMERGENCY_STOP_INPUT)
                .then_some(false),
        }
    }
}

impl DeviceInfo for StubContactorBank {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        self.rate_hz
    }

    fn health(&self) -> SensorHealth {
        self.health
    }
}

#[expect(
    clippy::expect_used,
    reason = "simulation stub: a poisoned mutex means another thread panicked holding it, and the port methods here are infallible or return domain errors that do not describe a poisoned lock. Real device drivers get no such allowance — that is the point of the gate."
)]
impl ContactorPort for StubContactorBank {
    fn capabilities(&self) -> ContactorCapability {
        self.capabilities
    }

    fn supported_ids(&self) -> &[ContactorId] {
        &self.supported_ids
    }

    fn latest_telemetry(&self) -> Option<&ContactorTelemetry> {
        self.telemetry.as_ref()
    }

    fn set_desired_state(
        &self,
        id: ContactorId,
        state: RequestableState,
    ) -> Result<(), ContactorCommandError> {
        if !self.supported_ids.contains(&id) {
            return Err(ContactorCommandError::UnknownId {
                id: format!("{id}"),
            });
        }
        self.command_state
            .lock()
            .expect("StubContactorBank command_state mutex poisoned")
            .desired
            .insert(id, state);
        Ok(())
    }

    fn desired_state(&self, id: ContactorId) -> Option<RequestableState> {
        if !self.supported_ids.contains(&id) {
            return None;
        }
        self.command_state
            .lock()
            .expect("StubContactorBank command_state mutex poisoned")
            .desired
            .get(&id)
            .copied()
    }

    fn reset_bank(&self) -> Result<(), ContactorCommandError> {
        if !self
            .capabilities
            .contains(ContactorCapability::REMOTE_RESET)
        {
            return Err(ContactorCommandError::CapabilityMissing {
                capability: "REMOTE_RESET",
            });
        }
        self.command_state
            .lock()
            .expect("StubContactorBank command_state mutex poisoned")
            .desired
            .clear();
        Ok(())
    }
}
