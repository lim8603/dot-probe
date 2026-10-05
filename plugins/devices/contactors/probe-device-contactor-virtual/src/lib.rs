//! `VirtualContactorBank` — behavioural virtual [`ContactorPort`].
//!
//! Models the contactor bank of a powered robot: the main contactor closed, the
//! precharge relay and the charge contactor open, no fault. Every read refreshes
//! the frame's timestamp, so the safety thread watches it like a real controller
//! and grades its report. It refuses commands: nothing in the robot sequences the
//! contactors yet, and a bank that silently ignored them would hide that.

use probe_device::contactor::{
    ContactorCapability, ContactorCommandError, ContactorId, ContactorPort,
    ContactorProtectionFlags, ContactorSnapshot, ContactorState, ContactorTelemetry,
    RequestableState,
};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
};

/// The bank's contactors and the state each holds.
const BANK: [(ContactorId, ContactorState); 3] = [
    (ContactorId::Main, ContactorState::Closed),
    (ContactorId::Precharge, ContactorState::Open),
    (ContactorId::Charge, ContactorState::Open),
];

/// Behavioural virtual contactor bank.
#[derive(Debug)]
pub struct VirtualContactorBank {
    id: String,
    ids: [ContactorId; 3],
    /// Refreshed in place on every read; `None` before the first.
    telemetry: Option<ContactorTelemetry>,
    epoch: std::time::Instant,
    connected: bool,
}

impl VirtualContactorBank {
    /// A bank reporting a powered robot.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ids: BANK.map(|(id, _)| id),
            telemetry: None,
            epoch: std::time::Instant::now(),
            connected: false,
        }
    }
}

impl DeviceInfo for VirtualContactorBank {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        20.0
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

impl DeviceDriver for VirtualContactorBank {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        // Lossless: u64 milliseconds outlast any uptime.
        #[allow(clippy::cast_possible_truncation)]
        let now = self.epoch.elapsed().as_millis() as u64;
        let frame = self.telemetry.get_or_insert_with(|| ContactorTelemetry {
            timestamp_ms: 0,
            snapshots: BANK
                .iter()
                .map(|&(id, state)| ContactorSnapshot {
                    id,
                    state,
                    coil_current_ma: None,
                    coil_temperature_c: None,
                    aux_feedback_matches: None,
                    cycle_count: None,
                    last_transition_result: None,
                })
                .collect(),
            protection_flags: ContactorProtectionFlags::empty(),
            controller_temperature_c: None,
            controller_supply_voltage_v: None,
            estop_asserted: None,
        });
        frame.timestamp_ms = frame.timestamp_ms.max(now);
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualContactorBank {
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
        Ok(())
    }
}

impl ContactorPort for VirtualContactorBank {
    fn capabilities(&self) -> ContactorCapability {
        ContactorCapability::PRECHARGE
    }
    fn supported_ids(&self) -> &[ContactorId] {
        &self.ids
    }
    fn latest_telemetry(&self) -> Option<&ContactorTelemetry> {
        self.telemetry.as_ref()
    }
    fn set_desired_state(
        &self,
        id: ContactorId,
        _state: RequestableState,
    ) -> Result<(), ContactorCommandError> {
        if !self.ids.contains(&id) {
            return Err(ContactorCommandError::UnknownId { id: id.to_string() });
        }
        Err(ContactorCommandError::PortUnavailable {
            reason: "the virtual bank reports a fixed powered state".into(),
        })
    }
    fn desired_state(&self, _id: ContactorId) -> Option<RequestableState> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected_bank() -> VirtualContactorBank {
        let mut b = VirtualContactorBank::new("contactor-v");
        b.connect(Duration::from_millis(1)).unwrap();
        b
    }

    #[test]
    fn each_read_publishes_a_valid_powered_frame() {
        let mut b = connected_bank();
        assert!(b.latest_telemetry().is_none(), "nothing read yet");
        b.read().unwrap();
        let first = b.latest_telemetry().unwrap().clone();
        first.validate().unwrap();
        first
            .validate_for_capabilities(b.capabilities(), b.supported_ids())
            .unwrap();
        let state = |id| first.snapshots.iter().find(|s| s.id == id).map(|s| s.state);
        assert_eq!(state(ContactorId::Main), Some(ContactorState::Closed));
        assert_eq!(state(ContactorId::Precharge), Some(ContactorState::Open));
        assert_eq!(state(ContactorId::Charge), Some(ContactorState::Open));

        std::thread::sleep(Duration::from_millis(2));
        b.read().unwrap();
        assert!(b.latest_telemetry().unwrap().timestamp_ms > first.timestamp_ms);
    }

    #[test]
    fn commands_are_refused() {
        let b = connected_bank();
        assert!(matches!(
            b.set_desired_state(ContactorId::Main, RequestableState::Open),
            Err(ContactorCommandError::PortUnavailable { .. })
        ));
        assert!(matches!(
            b.set_desired_state(ContactorId::Custom(1), RequestableState::Open),
            Err(ContactorCommandError::UnknownId { .. })
        ));
        assert_eq!(b.desired_state(ContactorId::Main), None);
    }

    #[test]
    fn a_disconnected_bank_fails_its_cycle() {
        let mut b = VirtualContactorBank::new("contactor-v");
        assert_eq!(b.read().unwrap_err(), DeviceError::NotConnected);
    }
}
