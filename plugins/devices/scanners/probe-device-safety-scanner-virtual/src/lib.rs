//! `VirtualSafetyScanner` — behavioural virtual [`ProtectiveStopPort`].
//!
//! Models a safety scanner (or the safety controller in front of several) that
//! switches field sets the way the device does: a requested set is sent on the
//! driver's `write` and the device reports it active from then on. Nothing is
//! ever in its fields and its E-Stop is never pressed, because no simulated
//! world feeds it obstacles; it lets a virtual robot run the real field-set
//! selection and speed limits end to end. See ADR-079.
//!
//! It tests itself as it connects and reports the result, passed unless built with
//! [`VirtualSafetyScanner::failing_self_test`] or, never reporting one,
//! [`VirtualSafetyScanner::silent_self_test`], so a virtual robot goes through the
//! start-up check a real one does. See ADR-090.

use probe_device::protective_stop::{
    ProtectiveStopCapability, ProtectiveStopPort, SafetyZone, SelfTest,
};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
};

/// Behavioural virtual safety scanner.
#[derive(Debug)]
pub struct VirtualSafetyScanner {
    id: String,
    capabilities: ProtectiveStopCapability,
    /// The set asked for, sent on the next write.
    requested: Option<u8>,
    /// The set the device reports active.
    active: Option<u8>,
    connected: bool,
    /// What its self test finds once it connects.
    finds: SelfTest,
}

impl VirtualSafetyScanner {
    /// A scanner with switchable field sets; with `speed_monitoring` it also declares
    /// the safety controller's speed monitoring, which never trips.
    #[must_use]
    pub fn new(id: impl Into<String>, speed_monitoring: bool) -> Self {
        let mut capabilities = ProtectiveStopCapability::E_STOP
            | ProtectiveStopCapability::ZONE_MONITORING
            | ProtectiveStopCapability::FIELD_SETS
            | ProtectiveStopCapability::SELF_TEST;
        if speed_monitoring {
            capabilities = capabilities | ProtectiveStopCapability::SPEED_MONITORING;
        }
        Self {
            id: id.into(),
            capabilities,
            requested: None,
            active: None,
            connected: false,
            finds: SelfTest::Passed,
        }
    }

    /// A scanner whose self test fails, as a device unfit to guard the robot reports.
    #[must_use]
    pub fn failing_self_test(mut self) -> Self {
        self.finds = SelfTest::Failed;
        self
    }

    /// A scanner that answers but never reports its self test's result, as a device
    /// whose test hangs does.
    #[must_use]
    pub fn silent_self_test(mut self) -> Self {
        self.finds = SelfTest::NotReported;
        self
    }
}

impl DeviceInfo for VirtualSafetyScanner {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        25.0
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

impl DeviceDriver for VirtualSafetyScanner {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        if self.requested.is_some() {
            self.active = self.requested;
        }
        Ok(())
    }
}

impl Connectable for VirtualSafetyScanner {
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
    /// A restarted device has no set active until it is sent one again.
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.requested = None;
        self.active = None;
        Ok(())
    }
}

impl ProtectiveStopPort for VirtualSafetyScanner {
    fn capabilities(&self) -> ProtectiveStopCapability {
        self.capabilities
    }
    fn emergency_stop_active(&self) -> bool {
        false
    }
    fn is_zone_violated(&self, _zone: SafetyZone) -> bool {
        false
    }
    fn active_field_set(&self) -> Option<u8> {
        self.active
    }
    fn select_field_set(&mut self, set: u8) {
        self.requested = Some(set);
    }
    /// Nothing before it first connects.
    fn self_test(&self) -> SelfTest {
        if self.connected {
            self.finds
        } else {
            SelfTest::NotReported
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected_scanner() -> VirtualSafetyScanner {
        let mut s = VirtualSafetyScanner::new("scan-v", false);
        s.connect(Duration::from_millis(1)).unwrap();
        s
    }

    #[test]
    fn a_requested_set_is_active_after_the_next_write() {
        let mut s = connected_scanner();
        assert_eq!(s.active_field_set(), None);
        s.select_field_set(3);
        assert_eq!(s.active_field_set(), None, "not sent yet");
        s.read().unwrap();
        s.write().unwrap();
        assert_eq!(s.active_field_set(), Some(3));
        s.select_field_set(1);
        s.write().unwrap();
        assert_eq!(s.active_field_set(), Some(1));
    }

    #[test]
    fn a_reset_device_forgets_its_set() {
        let mut s = connected_scanner();
        s.select_field_set(2);
        s.write().unwrap();
        s.reset().unwrap();
        s.connect(Duration::from_millis(1)).unwrap();
        s.write().unwrap();
        assert_eq!(s.active_field_set(), None);
    }

    #[test]
    fn its_fields_stay_clear() {
        let s = connected_scanner();
        assert!(!s.emergency_stop_active());
        assert!(!s.is_zone_violated(SafetyZone::HardwareProtective));
        assert!(!s.is_zone_violated(SafetyZone::SoftwareProtective));
        assert_eq!(s.warning_fields_violated(), 0);
        assert!(!s.speed_monitor_tripped());
    }

    #[test]
    fn speed_monitoring_is_declared_only_when_asked() {
        let field_sets = VirtualSafetyScanner::new("a", false).capabilities();
        assert!(field_sets.contains(ProtectiveStopCapability::FIELD_SETS));
        assert!(!field_sets.contains(ProtectiveStopCapability::SPEED_MONITORING));
        let controller = VirtualSafetyScanner::new("b", true).capabilities();
        assert!(controller.contains(ProtectiveStopCapability::SPEED_MONITORING));
    }

    #[test]
    fn it_reports_its_self_test_once_connected() {
        let s = VirtualSafetyScanner::new("scan-v", false);
        assert!(
            s.capabilities()
                .contains(ProtectiveStopCapability::SELF_TEST)
        );
        assert_eq!(s.self_test(), SelfTest::NotReported);
        assert_eq!(connected_scanner().self_test(), SelfTest::Passed);
        let mut silent = VirtualSafetyScanner::new("scan-v", false).silent_self_test();
        silent.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(silent.self_test(), SelfTest::NotReported, "never a result");
        let mut failing = VirtualSafetyScanner::new("scan-v", false).failing_self_test();
        failing.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(failing.self_test(), SelfTest::Failed);
    }

    #[test]
    fn a_disconnected_scanner_fails_its_cycle() {
        let mut s = VirtualSafetyScanner::new("scan-v", false);
        assert_eq!(s.read().unwrap_err(), DeviceError::NotConnected);
        assert_eq!(s.write().unwrap_err(), DeviceError::NotConnected);
    }
}
