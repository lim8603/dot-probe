//! `VirtualBrakeBank` — behavioural virtual [`BrakePort`].
//!
//! Models a bank of motor-integrated brakes, one per drive wheel, that move to the
//! state each write sends over a few driver cycles: `Transitioning` until then,
//! `Completed` once there. It starts engaged and comes back engaged after a reset,
//! the safe state of a brake whose controller restarted. A virtual robot with it runs
//! the real brake handling: held while standing, driving only once every brake
//! reports released. See ADR-079.
//!
//! Its release switches report each brake once it is there, so the start-up check
//! reads them as a real bank's. Built [`stuck_released`](VirtualBrakeBank::stuck_released),
//! or while its [`BrakeCause`] says so, it is a bank whose brakes do not hold:
//! released, and through every engage, which it flags as an engage timeout once
//! [`ENGAGE_BUDGET_READS`] reads have passed. Lifting the cause lets the brakes move
//! to the next state they are sent and clears the flag. See ADR-090 and ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use probe_device::brake::{
    BrakeCapability, BrakeCommandError, BrakeId, BrakePort, BrakeProtectionFlags, BrakeSnapshot,
    BrakeState, BrakeTelemetry, RequestableBrakeState, TransitionResult,
};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

/// How many reads a brake told to engage may go on reporting released before the
/// bank flags the engage timeout: a second at its rate.
pub const ENGAGE_BUDGET_READS: u32 = 20;

/// What a simulation does to a [`VirtualBrakeBank`] from outside its device thread:
/// leaves its brakes released whatever they are sent. A clone acts on the same bank.
#[derive(Debug, Clone, Default)]
pub struct BrakeCause(Arc<AtomicBool>);

impl BrakeCause {
    /// Sticks the brakes released, or frees them.
    pub fn stick_released(&self, stuck: bool) {
        self.0.store(stuck, Ordering::Release);
    }

    fn stuck(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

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
    /// Built with brakes that never hold.
    stuck_released: bool,
    cause: BrakeCause,
    /// Its brakes do not hold now, whatever they are sent: built so, or the cause
    /// as the last read found it.
    stuck: bool,
    /// Reads since each stuck brake was sent `Engaged`.
    engaging: Vec<u32>,
    link: LinkCause,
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
                release_switch_feedback: Some(false),
                power_logic: None,
                last_transition_result: None,
            })
            .collect();
        Self {
            id: id.into(),
            desired: vec![None; ids.len()],
            remaining: vec![0; ids.len()],
            engaging: vec![0; ids.len()],
            ids,
            transition_cycles,
            telemetry: BrakeTelemetry {
                timestamp_ms: 0,
                snapshots,
                protection_flags: BrakeProtectionFlags::empty(),
            },
            epoch: std::time::Instant::now(),
            connected: false,
            stuck_released: false,
            cause: BrakeCause::default(),
            stuck: false,
            link: LinkCause::default(),
        }
    }

    /// The same bank with brakes that do not hold: released from the start, and an
    /// engage that leaves them released, flagged once [`ENGAGE_BUDGET_READS`] reads
    /// have passed.
    #[must_use]
    pub fn stuck_released(mut self) -> Self {
        self.stuck_released = true;
        self.set_stuck(true);
        self
    }

    /// A bank that reads `cause` each cycle.
    #[must_use]
    pub fn with_cause(mut self, cause: BrakeCause) -> Self {
        self.cause = cause;
        self
    }

    /// A bank whose link is `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }

    /// Sticks the brakes released, or frees them to move to the next state they are
    /// sent, the engage timeout cleared.
    fn set_stuck(&mut self, stuck: bool) {
        self.stuck = stuck;
        if stuck {
            self.release_all();
            self.remaining.fill(0);
        } else {
            self.engaging.fill(0);
            self.telemetry.protection_flags =
                self.telemetry.protection_flags - BrakeProtectionFlags::ENGAGE_TIMEOUT;
        }
    }

    /// Every brake released, as one that does not hold reports itself.
    fn release_all(&mut self) {
        for snapshot in &mut self.telemetry.snapshots {
            snapshot.state = BrakeState::Released;
            snapshot.release_switch_feedback = Some(true);
        }
    }

    /// A stuck bank's read: counts the reads each brake has been told to engage, and
    /// flags the engage timeout past the budget.
    fn read_stuck(&mut self) {
        for i in 0..self.ids.len() {
            if self.desired[i] == Some(RequestableBrakeState::Engaged) {
                self.engaging[i] = self.engaging[i].saturating_add(1);
            } else {
                self.engaging[i] = 0;
            }
        }
        if self
            .engaging
            .iter()
            .any(|&reads| reads > ENGAGE_BUDGET_READS)
        {
            self.telemetry.protection_flags =
                self.telemetry.protection_flags | BrakeProtectionFlags::ENGAGE_TIMEOUT;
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
        self.link.request(&mut self.connected)?;
        let stuck = self.stuck_released || self.cause.stuck();
        if stuck != self.stuck {
            self.set_stuck(stuck);
        }
        if self.stuck {
            self.read_stuck();
            self.stamp();
            return Ok(());
        }
        for i in 0..self.ids.len() {
            if self.remaining[i] == 0 {
                continue;
            }
            self.remaining[i] -= 1;
            if self.remaining[i] == 0
                && let Some(desired) = self.desired[i]
            {
                arrive(&mut self.telemetry.snapshots[i], desired);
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
        self.link.request(&mut self.connected)?;
        for i in 0..self.ids.len() {
            let Some(desired) = self.desired[i] else {
                continue;
            };
            if self.stuck {
                continue;
            }
            let snapshot = &mut self.telemetry.snapshots[i];
            let moving_there = self.remaining[i] > 0;
            if snapshot.state == desired.as_state() || moving_there {
                continue;
            }
            if self.transition_cycles == 0 {
                arrive(snapshot, desired);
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
        self.link.connect()?;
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
            self.engaging[i] = 0;
            let snapshot = &mut self.telemetry.snapshots[i];
            snapshot.state = BrakeState::Engaged;
            snapshot.release_switch_feedback = Some(false);
            snapshot.last_transition_result = None;
        }
        self.telemetry.protection_flags = BrakeProtectionFlags::empty();
        if self.stuck {
            self.release_all();
        }
        Ok(())
    }
}

impl BrakePort for VirtualBrakeBank {
    fn capabilities(&self) -> BrakeCapability {
        BrakeCapability::RELEASE_SWITCH_FEEDBACK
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

/// A brake that has moved to `desired`, its release switch reporting so.
fn arrive(snapshot: &mut BrakeSnapshot, desired: RequestableBrakeState) {
    snapshot.state = desired.as_state();
    snapshot.release_switch_feedback = Some(snapshot.state == BrakeState::Released);
    snapshot.last_transition_result = Some(TransitionResult::Completed);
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

    fn switches(b: &VirtualBrakeBank) -> Vec<Option<bool>> {
        b.latest_telemetry()
            .unwrap()
            .snapshots
            .iter()
            .map(|s| s.release_switch_feedback)
            .collect()
    }

    #[test]
    fn its_release_switches_report_each_brake_once_it_is_there() {
        let mut b = connected_bank(1);
        assert_eq!(switches(&b), [Some(false); 2], "engaged from the start");
        send(&mut b, RequestableBrakeState::Released);
        b.write().unwrap();
        assert_eq!(
            switches(&b),
            [Some(false); 2],
            "still engaged while it moves"
        );
        b.read().unwrap();
        assert_eq!(switches(&b), [Some(true); 2]);
        send(&mut b, RequestableBrakeState::Engaged);
        b.write().unwrap();
        b.read().unwrap();
        assert_eq!(switches(&b), [Some(false); 2]);
        b.latest_telemetry()
            .unwrap()
            .validate_for_capabilities(b.capabilities(), b.supported_ids())
            .unwrap();
    }

    #[test]
    fn a_stuck_bank_stays_released_and_flags_the_engage_timeout_past_its_budget() {
        let mut b = connected_bank(1).stuck_released();
        assert_eq!(states(&b), [BrakeState::Released; 2]);
        assert_eq!(switches(&b), [Some(true); 2]);
        send(&mut b, RequestableBrakeState::Engaged);
        let flagged = |b: &VirtualBrakeBank| {
            b.latest_telemetry()
                .unwrap()
                .protection_flags
                .contains(BrakeProtectionFlags::ENGAGE_TIMEOUT)
        };
        for _ in 0..ENGAGE_BUDGET_READS {
            b.write().unwrap();
            b.read().unwrap();
        }
        assert!(!flagged(&b), "within its budget");
        assert_eq!(states(&b), [BrakeState::Released; 2]);
        b.write().unwrap();
        b.read().unwrap();
        assert!(flagged(&b));

        b.reset().unwrap();
        assert!(!flagged(&b), "a reset controller starts clean");
        assert_eq!(
            states(&b),
            [BrakeState::Released; 2],
            "and still does not hold"
        );
    }

    #[test]
    fn a_cause_sticks_the_brakes_and_lifting_it_lets_them_engage() {
        let cause = BrakeCause::default();
        let mut b = connected_bank(1).with_cause(cause.clone());
        let flagged = |b: &VirtualBrakeBank| {
            b.latest_telemetry()
                .unwrap()
                .protection_flags
                .contains(BrakeProtectionFlags::ENGAGE_TIMEOUT)
        };
        send(&mut b, RequestableBrakeState::Engaged);
        cause.stick_released(true);
        b.read().unwrap();
        assert_eq!(states(&b), [BrakeState::Released; 2], "from the next read");
        for _ in 0..=ENGAGE_BUDGET_READS {
            b.write().unwrap();
            b.read().unwrap();
        }
        assert!(flagged(&b));

        cause.stick_released(false);
        b.read().unwrap();
        assert!(!flagged(&b), "the flag goes with the cause");
        b.write().unwrap();
        b.read().unwrap();
        assert_eq!(
            states(&b),
            [BrakeState::Engaged; 2],
            "the engage sent holds"
        );
    }

    #[test]
    fn a_silent_bank_times_out_each_request() {
        let link = LinkCause::default();
        let mut b = connected_bank(1).with_link(link.clone());
        link.set(probe_device_link_virtual::LinkState::Silent);
        assert_eq!(b.read().unwrap_err(), DeviceError::Timeout);
        assert_eq!(b.write().unwrap_err(), DeviceError::Timeout);
        link.set(probe_device_link_virtual::LinkState::Up);
        b.read().unwrap();
    }
}
