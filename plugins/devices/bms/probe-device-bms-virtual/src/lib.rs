//! `VirtualBattery` — behavioural virtual [`BmsPort`] and [`PowerStatePort`].
//!
//! Models a battery whose state-of-charge drains by a fixed amount on each
//! driver `read()` cycle (or rises when charging), and the BMS in front of it:
//! every read publishes a frame with that state-of-charge, a pack voltage that
//! follows it, and a current whose sign says whether it charges. As the robot's
//! BMS its frames reach the safety thread, so a robot booted on virtual devices
//! runs the real battery alarms.
//!
//! Drain and charge are per-cycle (not wall-clock) so unit tests are
//! deterministic; the effective real-time rate is `per_cycle / cycle_interval`.
//! A battery given a [`ChargeSupply`] charges while the supply's power reaches the
//! pack and tells the supply once it is full; without one it charges only as
//! [`VirtualBattery::set_charging`] says.
//!
//! Its BMS raises a protection flag while its [`BmsCause`] names a fault, reads its
//! `SoC` ahead of the pack's while the cause has it jump, and reads no current with
//! the pack gaining nothing while the cause stops the charger's current; its
//! [`LinkCause`] makes it go silent or drop off. See ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use probe_device::bms::{BmsCapability, BmsPort, BmsProtectionFlags, BmsTelemetry, ChargeState};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, PowerStateCapability, PowerStatePort,
    SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

/// A fault a [`BmsCause`] has the BMS report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BmsFault {
    /// A cell past its temperature limit: for charging while the pack charges, for
    /// discharging otherwise.
    OverTemperature,
    /// A cell past its voltage limit: over while the pack charges, under otherwise.
    CellVoltage,
    /// A cell voltage or temperature sensor disconnected or shorted.
    SensorFault,
}

/// What a simulation does to a [`VirtualBattery`]'s BMS from outside its device
/// thread, from the next frame on: has it report a fault, read its `SoC` ahead of
/// the pack's, or read no current from a charger that delivers none. A clone acts
/// on the same BMS.
#[derive(Debug, Clone, Default)]
pub struct BmsCause {
    fault: Arc<AtomicU8>,
    /// What the BMS adds to the `SoC` it reads, as `f32` bits: the pack itself,
    /// its voltage and the current that moves it stay as they are.
    soc_offset: Arc<AtomicU32>,
    /// The charger powers the pack but no current flows.
    no_current: Arc<AtomicBool>,
}

impl BmsCause {
    /// Has the BMS report `fault`, or nothing when `None`.
    pub fn set(&self, fault: Option<BmsFault>) {
        let code = match fault {
            None => 0,
            Some(BmsFault::OverTemperature) => 1,
            Some(BmsFault::CellVoltage) => 2,
            Some(BmsFault::SensorFault) => 3,
        };
        self.fault.store(code, Ordering::Release);
    }

    /// Has the BMS read its `SoC` `by` above the pack's (`0` for none), as an
    /// estimate gone wrong does: the jump comes with no charge to explain it.
    pub fn jump_soc(&self, by: f32) {
        let by = if by.is_finite() {
            by.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.soc_offset.store(by.to_bits(), Ordering::Release);
    }

    /// Stops the current a charger delivers (`true`) or lets it flow again: the
    /// pack, still read as charging, gains nothing and the BMS reads no current.
    pub fn stop_charge_current(&self, stopped: bool) {
        self.no_current.store(stopped, Ordering::Release);
    }

    fn soc_offset(&self) -> f32 {
        f32::from_bits(self.soc_offset.load(Ordering::Acquire))
    }

    fn no_current(&self) -> bool {
        self.no_current.load(Ordering::Acquire)
    }

    /// The flag the fault raises in a frame, as the pack is `charging` or not.
    fn flags(&self, charging: bool) -> BmsProtectionFlags {
        match (self.fault.load(Ordering::Acquire), charging) {
            (1, true) => BmsProtectionFlags::CELL_OVERTEMP_CHARGE,
            (1, false) => BmsProtectionFlags::CELL_OVERTEMP_DISCHARGE,
            (2, true) => BmsProtectionFlags::CELL_OVERVOLTAGE,
            (2, false) => BmsProtectionFlags::CELL_UNDERVOLTAGE,
            (3, _) => BmsProtectionFlags::SENSOR_FAULT,
            _ => BmsProtectionFlags::empty(),
        }
    }
}

/// Series cells in the pack: a 48 V class lithium-ion pack.
const CELLS: u32 = 14;
/// Cell voltage at empty and the rise to full, V.
const CELL_EMPTY_V: f32 = 3.0;
const CELL_SPAN_V: f32 = 1.2;
/// Pack current while draining or charging, A.
const PACK_CURRENT_A: f32 = 10.0;

/// What charges a battery from outside it: a charger whose power reaches the pack
/// through whatever stands between them. Asked on every read from the device
/// thread, so it must neither block nor allocate.
pub trait ChargeSupply: Send + Sync + std::fmt::Debug {
    /// Power reaches the pack this cycle.
    fn powered(&mut self) -> bool;
    /// The pack is full while powered, as a BMS tells its charger.
    fn full(&mut self);
}

/// How hard the robot works its pack this cycle, beside what it always draws.
pub trait Load: Send + Sync + std::fmt::Debug {
    /// The share of its full draw it draws now, `[0, 1]`.
    fn share(&mut self) -> f32;
}

/// Behavioural virtual battery / power source.
#[derive(Debug)]
pub struct VirtualBattery {
    id: String,
    soc: f32,
    /// State-of-charge consumed per [`read`](DeviceDriver::read) cycle, at full
    /// draw where a [`Load`] says how hard the robot works.
    drain_per_cycle: f32,
    /// State-of-charge consumed per read cycle standing, with a [`Load`].
    idle_drain_per_cycle: f32,
    /// Says how hard the robot works each read; without one, every read drains
    /// [`Self::drain_per_cycle`].
    load: Option<Box<dyn Load>>,
    /// State-of-charge gained per read cycle while charging.
    charge_per_cycle: f32,
    /// Decides `charging` on every read when present.
    supply: Option<Box<dyn ChargeSupply>>,
    /// Below this SOC the battery refuses autonomous operation.
    min_operate_soc: f32,
    /// The pack's capacity, Ah: with one, the current reported is what moved the
    /// `SoC` since the last read, so a robot judging its `SoC` against its current
    /// finds them agree; without one, a fixed [`PACK_CURRENT_A`].
    capacity_ah: Option<f32>,
    /// The `SoC` before this read's change.
    soc_before: f32,
    charging: bool,
    connected: bool,
    /// The BMS frame, refreshed in place on every read; `None` before the first.
    telemetry: Option<BmsTelemetry>,
    epoch: std::time::Instant,
    cause: BmsCause,
    link: LinkCause,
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
            idle_drain_per_cycle: drain_per_cycle.max(0.0),
            load: None,
            charge_per_cycle: drain_per_cycle.max(0.0),
            supply: None,
            min_operate_soc: 0.10,
            capacity_ah: None,
            soc_before: initial_soc.clamp(0.0, 1.0),
            charging: false,
            connected: false,
            telemetry: None,
            epoch: std::time::Instant::now(),
            cause: BmsCause::default(),
            link: LinkCause::default(),
        }
    }

    /// A battery whose BMS reads `cause` each cycle.
    #[must_use]
    pub fn with_cause(mut self, cause: BmsCause) -> Self {
        self.cause = cause;
        self
    }

    /// A battery whose BMS link is `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }

    /// Gains `charge_per_cycle` each read while charging, instead of what it drains.
    #[must_use]
    pub fn with_charge_rate(mut self, charge_per_cycle: f32) -> Self {
        self.charge_per_cycle = charge_per_cycle.max(0.0);
        self
    }

    /// A pack of `capacity_ah`, whose reported current is what moved its `SoC`.
    #[must_use]
    pub fn with_capacity(mut self, capacity_ah: f32) -> Self {
        self.capacity_ah = Some(capacity_ah).filter(|c| c.is_finite() && *c > 0.0);
        self
    }

    /// Drains as hard as `load` says the robot works: `idle_drain_per_cycle` each
    /// read standing, rising to the full drain with its share, so a robot left
    /// standing keeps its charge far longer than one driving.
    #[must_use]
    pub fn with_load(mut self, load: Box<dyn Load>, idle_drain_per_cycle: f32) -> Self {
        self.load = Some(load);
        self.idle_drain_per_cycle = idle_drain_per_cycle.clamp(0.0, self.drain_per_cycle);
        self
    }

    /// Charges while `supply` powers the pack, from the next read on;
    /// [`VirtualBattery::set_charging`] no longer decides it.
    #[must_use]
    pub fn with_supply(mut self, supply: Box<dyn ChargeSupply>) -> Self {
        self.supply = Some(supply);
        self
    }

    /// Writes this cycle's state into the BMS frame.
    fn publish_frame(&mut self) {
        // Lossless: u64 milliseconds outlast any uptime.
        #[allow(clippy::cast_possible_truncation)]
        let now = self.epoch.elapsed().as_millis() as u64;
        let draining = self.drain_per_cycle > 0.0;
        let (fixed, state) = match (self.charging, draining) {
            (true, _) => (-PACK_CURRENT_A, ChargeState::Charging),
            (false, true) => (PACK_CURRENT_A, ChargeState::Discharging),
            (false, false) => (0.0, ChargeState::Idle),
        };
        let since_ms = self
            .telemetry
            .as_ref()
            .map_or(0, |t| now.saturating_sub(t.timestamp_ms));
        let moved = self.soc_before - self.soc;
        // A pack held at empty or full moves no SoC: it reads the fixed current,
        // as a charger still powering a full pack does.
        let current = match self.capacity_ah {
            _ if self.charging && self.cause.no_current() => 0.0,
            Some(capacity) if since_ms > 0 && moved.abs() > 0.0 => {
                // A read interval in ms is small, which f32 holds exactly.
                #[allow(clippy::cast_precision_loss)]
                let hours = since_ms as f32 / 3_600_000.0;
                moved * capacity / hours
            }
            _ => fixed,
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
        // A jump the cause adds is in the reading only: the current above and the
        // voltage follow the pack's own SoC, so no charge explains it.
        frame.soc_reported = (self.soc + self.cause.soc_offset()).min(1.0);
        frame.pack_voltage_v = pack_voltage;
        frame.pack_current_a = current;
        frame.charge_state = state;
        frame.protection_flags = self.cause.flags(self.charging);
    }

    /// Switches the battery between draining and charging; a battery with a
    /// [`ChargeSupply`] follows the supply instead from its next read.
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
        self.link.request(&mut self.connected)?;
        self.soc_before = self.soc;
        if let Some(supply) = self.supply.as_mut() {
            self.charging = supply.powered();
            if self.charging && self.soc >= 1.0 {
                supply.full();
            }
        }
        if self.charging {
            if !self.cause.no_current() {
                self.soc = (self.soc + self.charge_per_cycle).min(1.0);
            }
        } else {
            let drain = match self.load.as_mut() {
                None => self.drain_per_cycle,
                Some(load) => (self.drain_per_cycle - self.idle_drain_per_cycle)
                    .mul_add(load.share().clamp(0.0, 1.0), self.idle_drain_per_cycle),
            };
            self.soc = (self.soc - drain).max(0.0);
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
    fn a_fault_cause_raises_its_flag_from_the_next_frame_until_it_is_lifted() {
        let cause = BmsCause::default();
        let mut b = connected_battery(0.5, 0.0).with_cause(cause.clone());
        let flags = |b: &VirtualBattery| b.latest_telemetry().unwrap().protection_flags;
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::empty());

        cause.set(Some(BmsFault::OverTemperature));
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::CELL_OVERTEMP_DISCHARGE);
        b.set_charging(true);
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::CELL_OVERTEMP_CHARGE);
        cause.set(Some(BmsFault::CellVoltage));
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::CELL_OVERVOLTAGE);
        b.set_charging(false);
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::CELL_UNDERVOLTAGE);
        cause.set(Some(BmsFault::SensorFault));
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::SENSOR_FAULT);

        cause.set(None);
        b.read().unwrap();
        assert_eq!(flags(&b), BmsProtectionFlags::empty());
    }

    #[test]
    fn a_silent_bms_publishes_no_frame() {
        let link = LinkCause::default();
        let mut b = connected_battery(0.5, 0.0).with_link(link.clone());
        b.read().unwrap();
        let stamp = b.latest_telemetry().unwrap().timestamp_ms;
        link.set(probe_device_link_virtual::LinkState::Silent);
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(b.read().unwrap_err(), DeviceError::Timeout);
        assert_eq!(b.latest_telemetry().unwrap().timestamp_ms, stamp);
    }

    #[test]
    fn drains_each_read_cycle() {
        let mut b = connected_battery(0.50, 0.10);
        b.read().unwrap();
        assert!((b.soc() - 0.40).abs() < 1e-6);
        b.read().unwrap();
        assert!((b.soc() - 0.30).abs() < 1e-6);
    }

    /// A battery told how hard the robot works drains its idle share standing and
    /// its full drain flat out, in proportion between.
    #[test]
    fn drains_as_hard_as_the_robot_works() {
        #[derive(Debug)]
        struct Fixed(std::sync::Arc<std::sync::Mutex<f32>>);
        impl Load for Fixed {
            fn share(&mut self) -> f32 {
                *self.0.lock().unwrap()
            }
        }
        let share = std::sync::Arc::new(std::sync::Mutex::new(0.0));
        let mut b = VirtualBattery::new("bat", 0.50, 0.10)
            .with_load(Box::new(Fixed(std::sync::Arc::clone(&share))), 0.01);
        b.connect(Duration::from_millis(1)).unwrap();
        b.read().unwrap();
        assert!((b.soc() - 0.49).abs() < 1e-6, "standing: {}", b.soc());
        *share.lock().unwrap() = 1.0;
        b.read().unwrap();
        assert!((b.soc() - 0.39).abs() < 1e-6, "flat out: {}", b.soc());
        *share.lock().unwrap() = 0.5;
        b.read().unwrap();
        assert!((b.soc() - 0.335).abs() < 1e-6, "half: {}", b.soc());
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

    /// A supply whose power the test switches, counting the times it heard the pack
    /// is full.
    #[derive(Debug, Clone, Default)]
    struct Switched {
        on: std::sync::Arc<std::sync::atomic::AtomicBool>,
        full: std::sync::Arc<std::sync::atomic::AtomicU32>,
    }

    impl ChargeSupply for Switched {
        fn powered(&mut self) -> bool {
            self.on.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn full(&mut self) {
            self.full.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    #[test]
    fn a_supply_charges_the_pack_while_it_powers_it_at_the_charge_rate() {
        let supply = Switched::default();
        let mut b = connected_battery(0.50, 0.01)
            .with_charge_rate(0.10)
            .with_supply(Box::new(supply.clone()));
        b.set_charging(true);
        b.read().unwrap();
        assert!(
            (b.soc() - 0.49).abs() < 1e-6,
            "the supply decides, not set_charging"
        );
        assert!(!b.is_charging());

        supply.on.store(true, std::sync::atomic::Ordering::Relaxed);
        b.read().unwrap();
        assert!((b.soc() - 0.59).abs() < 1e-6);
        assert!(b.is_charging());
        assert_eq!(
            BmsPort::latest_telemetry(&b).unwrap().charge_state,
            ChargeState::Charging
        );

        supply.on.store(false, std::sync::atomic::Ordering::Relaxed);
        b.read().unwrap();
        assert!((b.soc() - 0.58).abs() < 1e-6);
        assert_eq!(
            BmsPort::latest_telemetry(&b).unwrap().charge_state,
            ChargeState::Discharging
        );
    }

    #[test]
    fn a_full_pack_tells_its_supply_only_while_powered() {
        let supply = Switched::default();
        let mut b = connected_battery(0.95, 0.0)
            .with_charge_rate(0.10)
            .with_supply(Box::new(supply.clone()));
        supply.on.store(true, std::sync::atomic::Ordering::Relaxed);
        b.read().unwrap();
        assert!((b.soc() - 1.0).abs() < 1e-6);
        assert_eq!(supply.full.load(std::sync::atomic::Ordering::Relaxed), 0);
        b.read().unwrap();
        assert_eq!(supply.full.load(std::sync::atomic::Ordering::Relaxed), 1);

        supply.on.store(false, std::sync::atomic::Ordering::Relaxed);
        b.read().unwrap();
        assert_eq!(supply.full.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[test]
    fn a_pack_with_a_capacity_reports_the_current_that_moved_its_soc() {
        let mut b = connected_battery(0.5, 0.001).with_capacity(100.0);
        b.set_charging(true);
        b.read().unwrap();
        let first_ms = BmsPort::latest_telemetry(&b).unwrap().timestamp_ms;
        std::thread::sleep(Duration::from_millis(50));
        b.read().unwrap();
        let frame = BmsPort::latest_telemetry(&b).unwrap();
        // 0.001 of a 100 Ah pack is 0.1 Ah charged over the read interval.
        let interval_ms = u16::try_from(frame.timestamp_ms - first_ms).unwrap();
        let hours = f32::from(interval_ms) / 3_600_000.0;
        let expected = -0.1 / hours;
        assert!(
            ((frame.pack_current_a - expected) / expected).abs() < 1e-3,
            "current {} A, expected {expected} A",
            frame.pack_current_a
        );
    }

    #[test]
    fn a_full_pack_with_a_capacity_still_reads_its_charger() {
        let mut b = connected_battery(1.0, 0.001).with_capacity(100.0);
        b.set_charging(true);
        b.read().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        b.read().unwrap();
        let frame = BmsPort::latest_telemetry(&b).unwrap();
        assert!((frame.pack_current_a + PACK_CURRENT_A).abs() < 1e-6);
    }

    #[test]
    fn a_jump_is_in_the_reading_only_and_goes_once_lifted() {
        let cause = BmsCause::default();
        let mut b = connected_battery(0.5, 0.001)
            .with_capacity(100.0)
            .with_cause(cause.clone());
        b.set_charging(true);
        b.read().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        b.read().unwrap();
        let before = BmsPort::latest_telemetry(&b).unwrap().clone();

        cause.jump_soc(0.15);
        std::thread::sleep(Duration::from_millis(20));
        b.read().unwrap();
        let jumped = BmsPort::latest_telemetry(&b).unwrap().clone();
        assert!((b.soc() - 0.503).abs() < 1e-6, "the pack charges as before");
        assert!(
            (jumped.soc_reported - 0.653).abs() < 1e-6,
            "{}",
            jumped.soc_reported
        );
        let interval_ms = u16::try_from(jumped.timestamp_ms - before.timestamp_ms).unwrap();
        let moved_pack = -0.1 / (f32::from(interval_ms) / 3_600_000.0);
        assert!(
            ((jumped.pack_current_a - moved_pack) / moved_pack).abs() < 1e-3,
            "the current is what moved the pack, not the jump: {} A, expected {moved_pack} A",
            jumped.pack_current_a
        );
        // One read's charge moves the pack 0.017 V; the jump would move it 2.5 V.
        assert!(
            (jumped.pack_voltage_v - before.pack_voltage_v).abs() < 0.05,
            "the voltage follows the pack"
        );

        cause.jump_soc(0.9);
        b.read().unwrap();
        let capped = BmsPort::latest_telemetry(&b).unwrap().soc_reported;
        assert!((capped - 1.0).abs() < 1e-6, "a reading caps at full");

        cause.jump_soc(0.0);
        b.read().unwrap();
        let lifted = BmsPort::latest_telemetry(&b).unwrap().soc_reported;
        assert!((lifted - b.soc()).abs() < 1e-6, "lifted, it reads the pack");
    }

    #[test]
    fn a_charger_with_no_current_reads_charging_with_none_and_gains_nothing() {
        let cause = BmsCause::default();
        let mut b = connected_battery(0.5, 0.001)
            .with_capacity(100.0)
            .with_cause(cause.clone());
        b.set_charging(true);
        cause.stop_charge_current(true);
        b.read().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        b.read().unwrap();
        let frame = BmsPort::latest_telemetry(&b).unwrap();
        assert!((b.soc() - 0.5).abs() < 1e-6, "no charge: {}", b.soc());
        assert_eq!(frame.charge_state, ChargeState::Charging);
        assert!(
            frame.pack_current_a.abs() < 1e-6,
            "{} A",
            frame.pack_current_a
        );

        b.set_charging(false);
        b.read().unwrap();
        assert!(b.soc() < 0.5, "off the charger it drains as before");
        assert!(BmsPort::latest_telemetry(&b).unwrap().pack_current_a > 0.0);

        b.set_charging(true);
        cause.stop_charge_current(false);
        let drained = b.soc();
        b.read().unwrap();
        assert!(b.soc() > drained, "lifted, the charge flows again");
        assert!(BmsPort::latest_telemetry(&b).unwrap().pack_current_a < 0.0);
    }
}
