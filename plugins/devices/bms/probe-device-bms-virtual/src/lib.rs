//! `VirtualBattery` — behavioural virtual [`BmsPort`] and [`PowerStatePort`].
//!
//! Models a battery whose state-of-charge drains by a fixed amount on each
//! driver `read()` cycle (or rises when charging), and the BMS in front of it:
//! every read publishes a frame with that state-of-charge, a pack voltage that
//! follows it, and a current whose sign says whether it charges. As the robot's
//! BMS its frames reach the safety thread, so a robot booted on virtual devices
//! runs the real battery alarms.
//!
//! Drain is per-cycle (not wall-clock) so unit tests are deterministic; the
//! effective real-time rate is `drain_per_cycle / cycle_interval`. Nothing in a
//! running robot charges it yet.

use probe_device::bms::{BmsCapability, BmsPort, BmsProtectionFlags, BmsTelemetry, ChargeState};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, PowerStateCapability, PowerStatePort,
    SensorHealth, SensorStatus,
};

/// Series cells in the pack: a 48 V class lithium-ion pack.
const CELLS: u32 = 14;
/// Cell voltage at empty and the rise to full, V.
const CELL_EMPTY_V: f32 = 3.0;
const CELL_SPAN_V: f32 = 1.2;
/// Pack current while draining or charging, A.
const PACK_CURRENT_A: f32 = 10.0;

/// Behavioural virtual battery / power source.
#[derive(Debug)]
pub struct VirtualBattery {
    id: String,
    soc: f32,
    /// State-of-charge consumed per [`read`](DeviceDriver::read) cycle.
    drain_per_cycle: f32,
    /// Below this SOC the battery refuses autonomous operation.
    min_operate_soc: f32,
    charging: bool,
    connected: bool,
    /// The BMS frame, refreshed in place on every read; `None` before the first.
    telemetry: Option<BmsTelemetry>,
    epoch: std::time::Instant,
}

impl VirtualBattery {
    /// New virtual battery at `initial_soc` (`[0, 1]`) draining
    /// `drain_per_cycle` each read. Refuses operation below `0.10` SOC.
    #[must_use]
    pub fn new(id: impl Into<String>, initial_soc: f32, drain_per_cycle: f32) -> Self {
        Self {
            id: id.into(),
            soc: initial_soc.clamp(0.0, 1.0),
            drain_per_cycle: drain_per_cycle.max(0.0),
            min_operate_soc: 0.10,
            charging: false,
            connected: false,
            telemetry: None,
            epoch: std::time::Instant::now(),
        }
    }

    /// Writes this cycle's state into the BMS frame.
    fn publish_frame(&mut self) {
        // Lossless: u64 milliseconds outlast any uptime.
        #[allow(clippy::cast_possible_truncation)]
        let now = self.epoch.elapsed().as_millis() as u64;
        let draining = self.drain_per_cycle > 0.0;
        let (current, state) = match (self.charging, draining) {
            (true, _) => (-PACK_CURRENT_A, ChargeState::Charging),
            (false, true) => (PACK_CURRENT_A, ChargeState::Discharging),
            (false, false) => (0.0, ChargeState::Idle),
        };
        #[allow(clippy::cast_precision_loss)]
        // RATIONALE: CELLS is a small constant; f32 holds it exactly.
        let pack_voltage = (CELL_EMPTY_V + CELL_SPAN_V * self.soc) * CELLS as f32;
        let frame = self.telemetry.get_or_insert_with(|| BmsTelemetry {
            timestamp_ms: 0,
            soc_reported: 0.0,
            soc_estimated: None,
            soh: 1.0,
            pack_voltage_v: 0.0,
            pack_current_a: 0.0,
            pack_temperature_c: None,
            cell_voltages_v: Vec::new(),
            cell_temperatures_c: Vec::new(),
            min_cell_voltage_v: 0.0,
            max_cell_voltage_v: 0.0,
            avg_cell_voltage_v: 0.0,
            cycle_count: 0,
            discharge_current_limit_a: None,
            charge_current_limit_a: None,
            protection_flags: BmsProtectionFlags::empty(),
            charge_state: ChargeState::Idle,
        });
        frame.timestamp_ms = frame.timestamp_ms.max(now);
        frame.soc_reported = self.soc;
        frame.pack_voltage_v = pack_voltage;
        frame.pack_current_a = current;
        frame.charge_state = state;
    }

    /// Switches the battery between draining and charging.
    pub fn set_charging(&mut self, charging: bool) {
        self.charging = charging;
    }

    /// Current state-of-charge (`[0, 1]`).
    #[must_use]
    pub fn soc(&self) -> f32 {
        self.soc
    }
}

impl DeviceInfo for VirtualBattery {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        1.0
    }
    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.connected {
                SensorStatus::Ok
            } else {
                SensorStatus::Error
            },
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl DeviceDriver for VirtualBattery {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        if self.charging {
            self.soc = (self.soc + self.drain_per_cycle).min(1.0);
        } else {
            self.soc = (self.soc - self.drain_per_cycle).max(0.0);
        }
        self.publish_frame();
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualBattery {
    fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.connected = true;
        Ok(())
    }
    fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.connected = false;
        Ok(())
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.charging = false;
        Ok(())
    }
}

impl BmsPort for VirtualBattery {
    fn capabilities(&self) -> BmsCapability {
        BmsCapability::SOC_REPORTING
    }
    fn cell_count(&self) -> u32 {
        CELLS
    }
    fn latest_telemetry(&self) -> Option<&BmsTelemetry> {
        self.telemetry.as_ref()
    }
}

impl PowerStatePort for VirtualBattery {
    fn capabilities(&self) -> PowerStateCapability {
        PowerStateCapability::SOC_REPORTING | PowerStateCapability::CHARGING_DETECTION
    }
    fn soc(&self) -> f32 {
        self.soc
    }
    fn is_charging(&self) -> bool {
        self.charging
    }
    fn can_operate(&self) -> bool {
        self.soc >= self.min_operate_soc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected_battery(soc: f32, drain: f32) -> VirtualBattery {
        let mut b = VirtualBattery::new("bat-v", soc, drain);
        b.connect(Duration::from_millis(1)).unwrap();
        b
    }

    #[test]
    fn drains_each_read_cycle() {
        let mut b = connected_battery(0.50, 0.10);
        b.read().unwrap();
        assert!((b.soc() - 0.40).abs() < 1e-6);
        b.read().unwrap();
        assert!((b.soc() - 0.30).abs() < 1e-6);
    }

    #[test]
    fn charging_reverses_drain_and_clamps_full() {
        let mut b = connected_battery(0.95, 0.10);
        b.set_charging(true);
        b.read().unwrap();
        b.read().unwrap();
        assert!((b.soc() - 1.0).abs() < 1e-6, "should clamp at full");
        assert!(b.is_charging());
    }

    #[test]
    fn drain_clamps_at_empty() {
        let mut b = connected_battery(0.05, 0.10);
        b.read().unwrap();
        assert!(b.soc().abs() < 1e-6, "should clamp at empty");
    }

    #[test]
    fn can_operate_gates_on_min_soc() {
        let mut b = connected_battery(0.12, 0.05);
        assert!(b.can_operate());
        b.read().unwrap(); // 0.07 < 0.10
        assert!(!b.can_operate());
    }

    #[test]
    fn read_fails_when_disconnected() {
        let mut b = VirtualBattery::new("bat-v", 0.5, 0.1);
        assert_eq!(b.read().unwrap_err(), DeviceError::NotConnected);
    }

    #[test]
    fn each_read_publishes_a_valid_bms_frame_that_follows_the_charge() {
        let mut b = connected_battery(0.50, 0.10);
        assert!(BmsPort::latest_telemetry(&b).is_none(), "nothing read yet");
        b.read().unwrap();
        let frame = BmsPort::latest_telemetry(&b).unwrap().clone();
        frame.validate().unwrap();
        frame
            .validate_for_capabilities(BmsPort::capabilities(&b), b.cell_count())
            .unwrap();
        assert!((frame.soc_reported - 0.40).abs() < 1e-6);
        assert!(frame.pack_current_a > 0.0, "discharging");
        assert_eq!(frame.charge_state, ChargeState::Discharging);

        b.set_charging(true);
        b.read().unwrap();
        let charged = BmsPort::latest_telemetry(&b).unwrap();
        assert!(charged.pack_current_a < 0.0, "charging");
        assert_eq!(charged.charge_state, ChargeState::Charging);
        assert!(charged.pack_voltage_v > frame.pack_voltage_v);
        assert!(charged.timestamp_ms >= frame.timestamp_ms);
    }

    #[test]
    fn reports_capabilities_and_identity() {
        let b = connected_battery(0.5, 0.1);
        assert!(PowerStatePort::capabilities(&b).contains(PowerStateCapability::SOC_REPORTING));
        let port: &dyn PowerStatePort = &b;
        assert!((port.soc() - 0.5).abs() < 1e-6);
        assert_eq!(b.device_id(), "bat-v");
    }
}
