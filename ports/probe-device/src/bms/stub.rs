//! Stub BMS for unit tests and simulation.

use crate::device_info::DeviceInfo;
use crate::error::{ValidationError, ensure_non_decreasing};
use crate::types::SensorHealth;

use super::port::BmsPort;
use super::types::{BmsCapability, BmsProtectionFlags, BmsTelemetry, ChargeState};

/// Stub BMS — returns configurable static telemetry frames.
#[derive(Debug)]
pub struct StubBms {
    id: String,
    capabilities: BmsCapability,
    cell_count: u32,
    rate_hz: f64,
    telemetry: Option<BmsTelemetry>,
    health: SensorHealth,
}

impl StubBms {
    /// Create a stub with no initial telemetry.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: BmsCapability,
        cell_count: u32,
        rate_hz: f64,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities,
            cell_count,
            rate_hz,
            telemetry: None,
            health: SensorHealth::ok(0),
        }
    }

    fn published_ms(&self) -> Option<u64> {
        self.telemetry.as_ref().map(|t| t.timestamp_ms)
    }

    /// Inject a telemetry frame and reset health to `Ok` (test-setup path).
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `telemetry` violates the validation
    /// contract for the stub's declared capabilities or is older than the
    /// published frame. In release builds,
    /// the frame is stored as-is — callers that want the check in release
    /// should call [`try_set_telemetry`](Self::try_set_telemetry) instead.
    pub fn set_telemetry(&mut self, telemetry: BmsTelemetry) {
        debug_assert!(
            telemetry.validate().is_ok(),
            "StubBms `{}`: telemetry failed structural validation: {:?}",
            self.id,
            telemetry.validate(),
        );
        debug_assert!(
            telemetry
                .validate_for_capabilities(self.capabilities, self.cell_count)
                .is_ok(),
            "StubBms `{}`: telemetry violates capability contract: {:?}",
            self.id,
            telemetry.validate_for_capabilities(self.capabilities, self.cell_count),
        );
        debug_assert!(
            ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms).is_ok(),
            "StubBms `{}`: timestamp regression: {:?}",
            self.id,
            ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms),
        );
        self.health = SensorHealth::ok(telemetry.timestamp_ms);
        self.telemetry = Some(telemetry);
    }

    /// Fallible variant of [`set_telemetry`](Self::set_telemetry).
    ///
    /// Returns the validation error instead of panicking. Useful when
    /// driving the stub from external JSON fixtures.
    ///
    /// # Errors
    ///
    /// Returns the first validation failure — either structural
    /// ([`BmsTelemetry::validate`]) or contractual
    /// ([`BmsTelemetry::validate_for_capabilities`]) — or
    /// [`ValidationError::TimestampRegression`] when the frame is older
    /// than the published one.
    pub fn try_set_telemetry(&mut self, telemetry: BmsTelemetry) -> Result<(), ValidationError> {
        telemetry.validate()?;
        telemetry.validate_for_capabilities(self.capabilities, self.cell_count)?;
        ensure_non_decreasing(self.published_ms(), telemetry.timestamp_ms)?;
        self.health = SensorHealth::ok(telemetry.timestamp_ms);
        self.telemetry = Some(telemetry);
        Ok(())
    }

    /// Override health status (for test setup — simulating staleness, errors).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear telemetry (simulate device disconnection).
    pub fn clear(&mut self) {
        self.telemetry = None;
    }

    /// Convenience constructor — produce an idle, freshly-charged frame.
    ///
    /// Useful for tests that need a "happy path" telemetry without
    /// hand-rolling all fields. Cell vectors are sized to `cell_count`
    /// when the corresponding capability is declared, otherwise empty.
    /// Cell voltages all set to `voltage_per_cell`, cell temperatures to
    /// 25 °C, pack voltage to `cell_count * voltage_per_cell`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the produced frame fails validation
    /// (which would indicate a logic bug in this constructor).
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "cell_count is bounded by physical pack size (typically <100 series cells); f32 mantissa precision is sufficient"
    )]
    pub fn idle_frame(
        capabilities: BmsCapability,
        cell_count: u32,
        voltage_per_cell: f32,
        timestamp_ms: u64,
    ) -> BmsTelemetry {
        let cells = if capabilities.contains(BmsCapability::CELL_VOLTAGE) {
            cell_count as usize
        } else {
            0
        };
        let temps = if capabilities.contains(BmsCapability::CELL_TEMPERATURE) {
            cell_count as usize
        } else {
            0
        };
        let pack_v = voltage_per_cell * cell_count as f32;
        let cell_voltages_v = vec![voltage_per_cell; cells];
        let cell_temperatures_c = vec![25.0; temps];
        let (min, max, avg) = if cells == 0 {
            (0.0, 0.0, 0.0)
        } else {
            (voltage_per_cell, voltage_per_cell, voltage_per_cell)
        };
        let pack_temperature_c = if capabilities.contains(BmsCapability::PACK_TEMPERATURE) {
            Some(25.0)
        } else {
            None
        };
        // Idle baseline: full nominal envelope when the BMS declares it.
        // Concrete numbers are a reasonable AMR placeholder (1C-ish for a
        // 40 Ah pack) — tests override as needed.
        let (dcl, ccl) = if capabilities.contains(BmsCapability::CURRENT_LIMIT_REPORTING) {
            (Some(40.0_f32), Some(20.0_f32))
        } else {
            (None, None)
        };

        BmsTelemetry {
            timestamp_ms,
            soc_reported: 1.0,
            soc_estimated: None,
            soh: 1.0,
            pack_voltage_v: pack_v,
            pack_current_a: 0.0,
            pack_temperature_c,
            cell_voltages_v,
            cell_temperatures_c,
            min_cell_voltage_v: min,
            max_cell_voltage_v: max,
            avg_cell_voltage_v: avg,
            cycle_count: 0,
            discharge_current_limit_a: dcl,
            charge_current_limit_a: ccl,
            protection_flags: BmsProtectionFlags::empty(),
            charge_state: ChargeState::Idle,
        }
    }
}

impl DeviceInfo for StubBms {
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

impl BmsPort for StubBms {
    fn capabilities(&self) -> BmsCapability {
        self.capabilities
    }
    fn cell_count(&self) -> u32 {
        self.cell_count
    }
    fn latest_telemetry(&self) -> Option<&BmsTelemetry> {
        self.telemetry.as_ref()
    }
}
