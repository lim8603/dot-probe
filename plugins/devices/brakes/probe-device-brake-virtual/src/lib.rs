//! `VirtualBrakeBank` — behavioural virtual [`BrakePort`].
//!
//! Models a bank of motor-integrated brakes, one per drive wheel, that move to the
//! state each write sends over a few driver cycles: `Transitioning` until then,
//! `Completed` once there. It starts engaged and comes back engaged after a reset,
//! the safe state of a brake whose controller restarted. A virtual robot with it runs
//! the real brake handling: held while standing, driving only once every brake
//! reports released. See ADR-079.

use probe_device::brake::{
    BrakeCapability, BrakeCommandError, BrakeId, BrakePort, BrakeProtectionFlags, BrakeSnapshot,
    BrakeState, BrakeTelemetry, RequestableBrakeState, TransitionResult,
};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
};

/// Behavioural virtual brake bank.
#[derive(Debug)]
pub struct VirtualBrakeBank {
    id: String,
    ids: Vec<BrakeId>,
    /// The state each brake was last sent, by position in `ids`.
    desired: Vec<Option<RequestableBrakeState>>,
    /// Driver cycles left until each brake reaches its desired state.
    remaining: Vec<u32>,
    transition_cycles: u32,
    /// Kept and changed in place, so a cycle does not allocate.
    telemetry: BrakeTelemetry,
    epoch: std::time::Instant,
    connected: bool,
}

impl VirtualBrakeBank {
    /// A bank of `brakes` brakes (`MotorIntegrated(0)` up) that each take
    /// `transition_cycles` reads to engage or release; 0 moves them on the write.
    #[must_use]
    pub fn new(id: impl Into<String>, brakes: u8, transition_cycles: u32) -> Self {
        let ids: Vec<BrakeId> = (0..brakes).map(BrakeId::MotorIntegrated).collect();
        let snapshots = ids
            .iter()
            .map(|&id| BrakeSnapshot {
                id,
                state: BrakeState::Engaged,
                coil_current_ma: None,
                coil_temperature_c: None,
                release_switch_feedback: None,
                power_logic: None,
                last_transition_result: None,
            })
            .collect();
        Self {
            id: id.into(),
            desired: vec![None; ids.len()],
            remaining: vec![0; ids.len()],
            ids,
            transition_cycles,
            telemetry: BrakeTelemetry {
                timestamp_ms: 0,
                snapshots,
                protection_flags: BrakeProtectionFlags::empty(),
            },
            epoch: std::time::Instant::now(),
            connected: false,
        }
    }

    fn stamp(&mut self) {
        // Lossless: u64 milliseconds outlast any uptime.
        #[allow(clippy::cast_possible_truncation)]
        let now = self.epoch.elapsed().as_millis() as u64;
        self.telemetry.timestamp_ms = self.telemetry.timestamp_ms.max(now);
    }

    fn position(&self, id: BrakeId) -> Result<usize, BrakeCommandError> {
        self.ids
            .iter()
            .position(|&b| b == id)
            .ok_or_else(|| BrakeCommandError::UnknownId { id: id.to_string() })
    }
}

impl DeviceInfo for VirtualBrakeBank {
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

impl DeviceDriver for VirtualBrakeBank {
    /// Moves every transitioning brake one cycle on.
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        for i in 0..self.ids.len() {
            if self.remaining[i] == 0 {
                continue;
            }
            self.remaining[i] -= 1;
            if self.remaining[i] == 0
                && let Some(desired) = self.desired[i]
            {
                let snapshot = &mut self.telemetry.snapshots[i];
                snapshot.state = desired.as_state();
                snapshot.last_transition_result = Some(TransitionResult::Completed);
            }
        }
        self.stamp();
        Ok(())
    }

    /// Starts moving every brake whose sent state it is not in or moving to.
    fn write(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        for i in 0..self.ids.len() {
            let Some(desired) = self.desired[i] else {
                continue;
            };
            let snapshot = &mut self.telemetry.snapshots[i];
            let moving_there = self.remaining[i] > 0;
            if snapshot.state == desired.as_state() || moving_there {
                continue;
            }
            if self.transition_cycles == 0 {
                snapshot.state = desired.as_state();
                snapshot.last_transition_result = Some(TransitionResult::Completed);
            } else {
                snapshot.state = BrakeState::Transitioning;
                snapshot.last_transition_result = Some(TransitionResult::Pending);
                self.remaining[i] = self.transition_cycles;
            }
        }
        self.stamp();
        Ok(())
    }
}

impl Connectable for VirtualBrakeBank {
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
        for i in 0..self.ids.len() {
            self.desired[i] = None;
            self.remaining[i] = 0;
            let snapshot = &mut self.telemetry.snapshots[i];
            snapshot.state = BrakeState::Engaged;
            snapshot.last_transition_result = None;
        }
        Ok(())
    }
}

impl BrakePort for VirtualBrakeBank {
    fn capabilities(&self) -> BrakeCapability {
        BrakeCapability::empty()
    }
    fn supported_ids(&self) -> &[BrakeId] {
        &self.ids
    }
    fn latest_telemetry(&self) -> Option<&BrakeTelemetry> {
        Some(&self.telemetry)
    }
    fn set_desired_state(
        &mut self,
        id: BrakeId,
        state: RequestableBrakeState,
    ) -> Result<(), BrakeCommandError> {
        let i = self.position(id)?;
        if self.desired[i] != Some(state) {
            // A new state restarts the move, from wherever the brake is.
            self.remaining[i] = 0;
        }
        self.desired[i] = Some(state);
        Ok(())
    }
    fn desired_state(&self, id: BrakeId) -> Option<RequestableBrakeState> {
        self.position(id).ok().and_then(|i| self.desired[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected_bank(transition_cycles: u32) -> VirtualBrakeBank {
        let mut b = VirtualBrakeBank::new("brake-v", 2, transition_cycles);
        b.connect(Duration::from_millis(1)).unwrap();
        b
    }

    fn states(b: &VirtualBrakeBank) -> Vec<BrakeState> {
        b.latest_telemetry()
            .unwrap()
            .snapshots
            .iter()
            .map(|s| s.state)
            .collect()
    }

    fn send(b: &mut VirtualBrakeBank, state: RequestableBrakeState) {
        for i in 0..b.supported_ids().len() {
            let id = b.supported_ids()[i];
            b.set_desired_state(id, state).unwrap();
        }
    }

    #[test]
    fn it_starts_engaged_with_a_valid_frame() {
        let b = connected_bank(2);
        assert_eq!(states(&b), [BrakeState::Engaged; 2]);
        let frame = b.latest_telemetry().unwrap();
        frame.validate().unwrap();
        frame
            .validate_for_capabilities(b.capabilities(), b.supported_ids())
            .unwrap();
    }

    #[test]
    fn a_release_takes_its_cycles_and_an_engage_too() {
        let mut b = connected_bank(2);
        send(&mut b, RequestableBrakeState::Released);
        b.write().unwrap();
        assert_eq!(states(&b), [BrakeState::Transitioning; 2]);
        b.read().unwrap();
        b.write().unwrap();
        assert_eq!(states(&b), [BrakeState::Transitioning; 2], "one cycle in");
        b.read().unwrap();
        assert_eq!(states(&b), [BrakeState::Released; 2]);
        assert_eq!(
            b.latest_telemetry().unwrap().snapshots[0].last_transition_result,
            Some(TransitionResult::Completed)
        );

        send(&mut b, RequestableBrakeState::Engaged);
        b.write().unwrap();
        b.read().unwrap();
        b.read().unwrap();
        assert_eq!(states(&b), [BrakeState::Engaged; 2]);
    }

    #[test]
    fn a_new_state_mid_move_restarts_it() {
        let mut b = connected_bank(2);
        send(&mut b, RequestableBrakeState::Released);
        b.write().unwrap();
        b.read().unwrap();
        send(&mut b, RequestableBrakeState::Engaged);
        b.write().unwrap();
        b.read().unwrap();
        b.read().unwrap();
        assert_eq!(states(&b), [BrakeState::Engaged; 2]);
    }

    #[test]
    fn zero_cycles_move_on_the_write() {
        let mut b = connected_bank(0);
        send(&mut b, RequestableBrakeState::Released);
        b.write().unwrap();
        assert_eq!(states(&b), [BrakeState::Released; 2]);
    }

    #[test]
    fn a_reset_bank_is_engaged_and_forgets_what_it_was_sent() {
        let mut b = connected_bank(0);
        send(&mut b, RequestableBrakeState::Released);
        b.write().unwrap();
        b.reset().unwrap();
        assert_eq!(states(&b), [BrakeState::Engaged; 2]);
        assert_eq!(b.desired_state(BrakeId::MotorIntegrated(0)), None);
        assert_eq!(b.read().unwrap_err(), DeviceError::NotConnected);
    }

    #[test]
    fn an_unknown_brake_is_refused() {
        let mut b = connected_bank(0);
        assert!(
            b.set_desired_state(BrakeId::Parking, RequestableBrakeState::Released)
                .is_err()
        );
        assert_eq!(b.desired_state(BrakeId::Parking), None);
    }
}
