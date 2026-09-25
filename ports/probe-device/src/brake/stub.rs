//! Stub brake bank for unit tests and simulation.
//!
//! # Pattern
//!
//! Mirrors the BMS / Contactor stub pattern: telemetry is injected
//! externally via `&mut self` methods
//! ([`set_telemetry`](StubBrake::set_telemetry),
//! [`try_set_telemetry`](StubBrake::try_set_telemetry)) while the
//! trait-level command API
//! ([`set_desired_state`](BrakePort::set_desired_state)) uses interior
//! mutability (`Mutex`) to satisfy the `&self` trait signature. Consumers
//! treat the stub as a `Box<dyn BrakePort>`; the mutex boundary is hidden
//! from them.
//!
//! # Scope
//!
//! The stub does **NOT** auto-advance physical state on command — call
//! `set_desired_state(Parking, Released)` and the `Parking` snapshot in
//! cached telemetry stays `Engaged` until the test supplies a new frame.
//! This keeps the stub predictable and test-deterministic. Fault injection
//! helpers ([`inject_fault`](StubBrake::inject_fault),
//! [`force_state`](StubBrake::force_state)) mutate the cached telemetry
//! for scenario setup.
//!
//! # `StubBrakeNone`
//!
//! A zero-brake stub used to represent a vehicle with no addressable
//! brakes. [`supported_ids`](BrakePort::supported_ids) is empty, health
//! is always `Ok`, and all commands return
//! [`BrakeCommandError::UnknownId`].

use std::collections::HashMap;
use std::sync::Mutex;

use thiserror::Error;

use crate::device_info::DeviceInfo;
use crate::error::{ValidationError, ensure_non_decreasing};
use crate::types::{SensorHealth, SensorStatus};

use super::port::{BrakeCommandError, BrakePort};
use super::types::{
    BrakeCapability, BrakeId, BrakeProtectionFlags, BrakeSnapshot, BrakeState, BrakeTelemetry,
    RequestableBrakeState,
};

/// Error raised by [`StubBrake`] test-setup helpers.
///
/// Distinct from [`BrakeCommandError`] because these errors indicate
/// incorrect *test harness* usage (e.g., injecting a fault before any
/// telemetry is cached), not a production driver condition.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum StubInjectionError {
    /// No telemetry frame has been cached yet — call
    /// [`StubBrake::try_set_telemetry`] before injecting.
    #[error("no telemetry cached — call try_set_telemetry() first")]
    NoTelemetryCached,
    /// The requested [`BrakeId`] is not in `supported_ids`.
    #[error("brake id is not in supported_ids")]
    UnsupportedId,
}

/// Stub brake bank — returns configurable static telemetry and records
/// command state for round-trip verification.
#[derive(Debug)]
pub struct StubBrake {
    id: String,
    capabilities: BrakeCapability,
    supported_ids: Vec<BrakeId>,
    rate_hz: f64,
    telemetry: Option<BrakeTelemetry>,
    health: SensorHealth,
    command_state: Mutex<CommandState>,
}

#[derive(Debug, Default)]
struct CommandState {
    desired: HashMap<BrakeId, RequestableBrakeState>,
}

impl StubBrake {
    /// Create a stub with no initial telemetry and an empty desired-state
    /// map.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: BrakeCapability,
        supported_ids: impl Into<Vec<BrakeId>>,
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
    pub fn set_telemetry(&mut self, telemetry: BrakeTelemetry) {
        debug_assert!(
            telemetry.validate().is_ok(),
            "StubBrake `{}`: telemetry failed structural validation: {:?}",
            self.id,
            telemetry.validate(),
        );
        debug_assert!(
            telemetry
                .validate_for_capabilities(self.capabilities, &self.supported_ids)
                .is_ok(),
            "StubBrake `{}`: telemetry violates capability contract: {:?}",
            self.id,
            telemetry.validate_for_capabilities(self.capabilities, &self.supported_ids),
        );
        debug_assert!(
            ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms).is_ok(),
            "StubBrake `{}`: timestamp regression: {:?}",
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
    /// ([`BrakeTelemetry::validate`]) or contractual
    /// ([`BrakeTelemetry::validate_for_capabilities`]) — or
    /// [`ValidationError::TimestampRegression`] when the frame is older
    /// than the published one.
    pub fn try_set_telemetry(&mut self, telemetry: BrakeTelemetry) -> Result<(), ValidationError> {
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

    /// Force one brake into the given [`BrakeState`] in the cached
    /// telemetry frame.
    ///
    /// # Errors
    ///
    /// - [`StubInjectionError::NoTelemetryCached`] — no telemetry has
    ///   been injected yet.
    /// - [`StubInjectionError::UnsupportedId`] — `id` is not in the
    ///   stub's `supported_ids`.
    pub fn force_state(
        &mut self,
        id: BrakeId,
        state: BrakeState,
    ) -> Result<(), StubInjectionError> {
        let t = self
            .telemetry
            .as_mut()
            .ok_or(StubInjectionError::NoTelemetryCached)?;
        let snap = t
            .snapshots
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or(StubInjectionError::UnsupportedId)?;
        snap.state = state;
        Ok(())
    }

    /// OR the specified protection flags into the cached telemetry frame.
    ///
    /// # Errors
    ///
    /// Returns [`StubInjectionError::NoTelemetryCached`] when no
    /// telemetry has been injected yet.
    pub fn inject_fault(&mut self, flags: BrakeProtectionFlags) -> Result<(), StubInjectionError> {
        let t = self
            .telemetry
            .as_mut()
            .ok_or(StubInjectionError::NoTelemetryCached)?;
        t.protection_flags = t.protection_flags | flags;
        Ok(())
    }

    /// Convenience constructor — produce a "fully engaged, no faults"
    /// telemetry frame sized to the supplied capabilities and
    /// `supported_ids`. Capability-gated fields are populated with nominal
    /// values (0 mA coil current, 25 °C, release switch `false`,
    /// `SpringEngaged` power logic) or left `None`.
    ///
    /// The default state is [`BrakeState::Engaged`] — the safe baseline
    /// for a freshly initialised brake bank.
    #[must_use]
    pub fn idle_frame(
        capabilities: BrakeCapability,
        supported_ids: &[BrakeId],
        timestamp_ms: u64,
    ) -> BrakeTelemetry {
        let snapshots = supported_ids
            .iter()
            .map(|&id| BrakeSnapshot {
                id,
                state: BrakeState::Engaged,
                coil_current_ma: capabilities
                    .contains(BrakeCapability::COIL_CURRENT)
                    .then_some(0.0),
                coil_temperature_c: capabilities
                    .contains(BrakeCapability::COIL_TEMPERATURE)
                    .then_some(25.0),
                release_switch_feedback: capabilities
                    .contains(BrakeCapability::RELEASE_SWITCH_FEEDBACK)
                    .then_some(false),
                power_logic: capabilities
                    .contains(BrakeCapability::POWER_LOGIC_REPORTING)
                    .then_some(super::types::BrakePowerLogic::SpringEngaged),
                last_transition_result: None,
            })
            .collect();

        BrakeTelemetry {
            timestamp_ms,
            snapshots,
            protection_flags: BrakeProtectionFlags::empty(),
        }
    }
}

impl DeviceInfo for StubBrake {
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
impl BrakePort for StubBrake {
    fn capabilities(&self) -> BrakeCapability {
        self.capabilities
    }

    fn supported_ids(&self) -> &[BrakeId] {
        &self.supported_ids
    }

    fn latest_telemetry(&self) -> Option<&BrakeTelemetry> {
        self.telemetry.as_ref()
    }

    fn set_desired_state(
        &self,
        id: BrakeId,
        state: RequestableBrakeState,
    ) -> Result<(), BrakeCommandError> {
        if !self.supported_ids.contains(&id) {
            return Err(BrakeCommandError::UnknownId {
                id: format!("{id}"),
            });
        }
        self.command_state
            .lock()
            .expect("StubBrake command_state mutex poisoned")
            .desired
            .insert(id, state);
        Ok(())
    }

    fn desired_state(&self, id: BrakeId) -> Option<RequestableBrakeState> {
        if !self.supported_ids.contains(&id) {
            return None;
        }
        self.command_state
            .lock()
            .expect("StubBrake command_state mutex poisoned")
            .desired
            .get(&id)
            .copied()
    }

    fn reset_bank(&self) -> Result<(), BrakeCommandError> {
        if !self.capabilities.contains(BrakeCapability::REMOTE_RESET) {
            return Err(BrakeCommandError::CapabilityMissing {
                capability: "REMOTE_RESET",
            });
        }
        self.command_state
            .lock()
            .expect("StubBrake command_state mutex poisoned")
            .desired
            .clear();
        Ok(())
    }
}

// ── StubBrakeNone ─────────────────────────────────────────────────────

/// Zero-brake stub — represents a vehicle configured with no brakes.
///
/// [`supported_ids`](BrakePort::supported_ids) is empty, health is always
/// `Ok`, and every command returns [`BrakeCommandError::UnknownId`]. Use
/// this when a vehicle configuration explicitly declares no brake
/// hardware (versus an unconfigured port, which would simply not exist).
#[derive(Debug)]
pub struct StubBrakeNone {
    id: String,
}

impl StubBrakeNone {
    /// Create a brake-less stub with the given device id.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl DeviceInfo for StubBrakeNone {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        0.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl BrakePort for StubBrakeNone {
    fn capabilities(&self) -> BrakeCapability {
        BrakeCapability::empty()
    }

    fn supported_ids(&self) -> &[BrakeId] {
        &[]
    }

    fn latest_telemetry(&self) -> Option<&BrakeTelemetry> {
        None
    }

    fn set_desired_state(
        &self,
        id: BrakeId,
        _state: RequestableBrakeState,
    ) -> Result<(), BrakeCommandError> {
        Err(BrakeCommandError::UnknownId {
            id: format!("{id}"),
        })
    }

    fn desired_state(&self, _id: BrakeId) -> Option<RequestableBrakeState> {
        None
    }
}
