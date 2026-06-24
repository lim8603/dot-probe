//! `VirtualBattery` — behavioural virtual [`PowerStatePort`].
//!
//! Models a battery whose state-of-charge drains by a fixed amount on each
//! driver `read()` cycle (or rises when charging). As a
//! [`Connectable`](probe_device::Connectable) device it is owned and cycled by
//! the runtime's `DeviceManager`, so a robot booted on virtual devices sees a
//! plausibly-evolving power state rather than a frozen stub value.
//!
//! Drain is per-cycle (not wall-clock) so unit tests are deterministic; the
//! effective real-time rate is `drain_per_cycle / cycle_interval`.

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, PowerStateCapability, PowerStatePort,
    SensorHealth, SensorStatus,
};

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
        }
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
    fn reports_capabilities_and_identity() {
        let b = connected_battery(0.5, 0.1);
        assert!(
            b.capabilities()
                .contains(PowerStateCapability::SOC_REPORTING)
        );
        let port: &dyn PowerStatePort = &b;
        assert!((port.soc() - 0.5).abs() < 1e-6);
        assert_eq!(b.device_id(), "bat-v");
    }
}
