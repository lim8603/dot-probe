//! `SafetyThread` — independent safety monitoring at 10 ms (RT-high).
//!
//! Runs on a dedicated OS thread, separate from the control loop.
//! Publishes the worst-case [`AlarmGrade`] together
//! with the auxiliary [`MotionEnvelope`] / [`HealthDemand`] as **one**
//! [`RuntimeHealthSnapshot`] per cycle through a
//! [`HealthPublisher`] (wait-free, no lock). One value per cycle is what keeps a reader from pairing this
//! cycle's grade with the last cycle's envelope.
//!
//! Three independent monitors run every tick:
//!
//! - [`SafetyMonitor`] — battery `SoC` bands (with hysteresis), `BMS` /
//!   contactor protection flags, interlocks, E-Stop.
//! - [`PowerEnvelope`] — `DCL`-first acceleration derate, falling back
//!   to a `SoC` × temperature table.
//! - [`ChargeProgressMonitor`] — stagnation / no-current detection when
//!   the pack is in `ChargeState::Charging`.
//!
//! The alarm grade is the worst-wins max across the safety monitor and
//! any active charge-progress fault; the motion envelope is published
//! directly; the health demand is assembled once per tick via
//! [`HealthDemand::from_signals`].
//!
//! A charge contactor is a hazard only where nothing asked for it. While the
//! charge sequence holds the contactor ([`SafetyInputs::want_charge`]) or it
//! conducts, the envelope holds the robot still; a conducting contactor raises
//! `INTERLOCK_CHARGE_CONTACTOR_CONDUCTING` only when the sequence has not asked
//! for it closed and has not let it go within [`CHARGE_RELEASE_GRACE_MS`]: a
//! normal charge neither latches the robot nor leaves it waiting for a person.
//! A full stop opens the contactor at once, through the bank's device thread.
//! See ADR-079.

use std::thread::{self, JoinHandle};

use assert_no_alloc::{assert_no_alloc, permit_alloc};

use probe_device::contactor::ContactorState;
use probe_device::protective_stop::SelfTest;
use probe_device::{IndicatorMode, PioLink, SwitchPosition};
use probe_robot::RobotModeState;
use probe_robot::alarm::codes;
use probe_robot::alarm::{PIO_STAGES, PioRun};
use probe_robot::safety::SafetyMonitor;
use probe_robot::self_check::{
    CheckItem, CheckOccasion, CheckStep, DeviceSet, SelfCheck, StepState,
};
use probe_robot::snapshot::{BatteryStatus, ContactorBankStatus, ProtectiveFieldStatus};
use probe_robot::{
    ActiveAlarms, AlarmCode, AlarmFilter, AlarmGrade, AlarmTable, BatteryTemperatureLimits,
    ChargeProgressConfig, ChargeProgressMonitor, HealthDemand, MotionEnvelope, PowerEnvelope,
    PowerEnvelopeConfig, SocThresholds,
};

use crate::brake_binding::{self, BrakeFault};
use crate::judged_by::{Judge, Judged, JudgedBy};
use crate::thread::{
    HealthPublisher, Heartbeat, RuntimeHealthSnapshot, SharedHealth, ShutdownSignal, TickTimer,
};

/// Configuration for the safety thread.
#[derive(Debug, Clone)]
pub struct SafetyThreadConfig {
    /// Tick interval in milliseconds. Default: 10.
    pub interval_ms: u64,
    /// Battery caution threshold. Default: 0.20.
    pub battery_caution: f64,
    /// Battery warning threshold. Default: 0.15.
    pub battery_warning: f64,
    /// Battery danger threshold. Default: 0.08.
    pub battery_danger: f64,
    /// Battery emergency threshold. Default: 0.03.
    pub battery_emergency: f64,
    /// The cell temperatures the battery's alarms, the derate of the drive and the
    /// thermal demand all go by.
    pub battery_temperature: BatteryTemperatureLimits,
    /// Power-envelope configuration — `DCL` conversion factor and the
    /// nominal acceleration caps the fallback table derates from.
    pub power_envelope: PowerEnvelopeConfig,
    /// Charge-progress monitor configuration — `SoC`-rise / no-current
    /// windows and `CV`-plateau suppression.
    pub charge_progress: ChargeProgressConfig,
    /// `SoC` thresholds that drive the fleet-facing
    /// [`HealthDemand::charge`] axis. Kept separate from the
    /// safety-monitor thresholds so that the fleet's escalation ladder
    /// can be retuned without changing motion-gating behaviour.
    pub soc_thresholds: SocThresholds,
    /// Alarm grades and debounce for this model (ADR-079 D2).
    pub alarm_table: AlarmTable,
}

impl Default for SafetyThreadConfig {
    fn default() -> Self {
        // Match SafetyMonitor::new() defaults exactly.
        Self {
            interval_ms: 10,
            battery_caution: 0.20,
            battery_warning: 0.15,
            battery_danger: 0.08,
            battery_emergency: 0.03,
            battery_temperature: BatteryTemperatureLimits::DEFAULT,
            power_envelope: PowerEnvelopeConfig::default(),
            charge_progress: ChargeProgressConfig::default(),
            soc_thresholds: SocThresholds::default(),
            alarm_table: AlarmTable::catalog(),
        }
    }
}

/// No payload is moving in a handshake. See [`SafetyInputs::set_transferring`].
const TRANSFER_STILL: u64 = 0;
/// One is moving, with nothing reported failed.
const TRANSFER_MOVING: u64 = u64::MAX;
/// Its handshake failed, its report not yet numbered.
const TRANSFER_FAILING: u64 = u64::MAX - 1;

/// What the safety thread reads each cycle, shared with every thread that
/// needs to look at it or raise an E-Stop.
///
/// The battery and contactor snapshots are published by the one holder of
/// the matching [`SafetyFeeds`] and read without a lock: the safety loop
/// through a slot of its own, other readers through a peek. The E-Stop is
/// two counters any thread may move: requests made, and requests a clear has
/// covered. It stands while the first is ahead, so a clear only takes back the
/// requests its sender had seen and a newer one survives it. Work faults are
/// counted and covered the same way ([`ResetFrontier`]).
pub struct SafetyInputs {
    battery: crate::exchange::BroadcastHandle<BatteryStatus>,
    contactor: crate::exchange::BroadcastHandle<ContactorBankStatus>,
    estop_requests: std::sync::atomic::AtomicU64,
    estop_cleared_through: std::sync::atomic::AtomicU64,
    estop_clears: std::sync::atomic::AtomicU64,
    /// Those of the clears that are a person's reset at the robot, which alone lets go
    /// of a stop that has another cause than software's request.
    resets: std::sync::atomic::AtomicU64,
    /// Work faults reported so far, of every kind.
    work_reports: std::sync::atomic::AtomicU64,
    /// Work fault reports a person's reset has covered.
    work_cleared_through: std::sync::atomic::AtomicU64,
    /// Devices whose silence raises an alarm, registered once each after start-up.
    watched: [std::sync::OnceLock<WatchedDevice>; MAX_WATCHED_DEVICES],
    fields: crate::exchange::BroadcastHandle<ProtectiveFieldStatus>,
    /// The field set the control loop asks the safety scanner for: [`NO_FIELD_SET`] or
    /// the set number. Written by the control loop, read by the scanner's device thread.
    requested_field_set: std::sync::atomic::AtomicU16,
    /// The mode the operating switch selects, encoded by [`encode_mode`], with
    /// [`SWITCH_FITTED`] set once an operating-switch device is fitted. Written by the
    /// switch's device thread or the software switch, read by the control loop.
    ///
    /// One atomic for both, so the software switch's check that no device is fitted and
    /// its store are one compare-exchange: a device fitted in between makes the store
    /// fail, and the switch a person turned on the robot wins.
    operating_switch: std::sync::atomic::AtomicU8,
    /// Whether the fitted operating switch has fallen silent, its last reading no longer
    /// what a person has it on. Written by the safety loop alone, every cycle it watches
    /// the switch: kept apart from the reading, it never overwrites one that comes in as
    /// the switch answers again.
    switch_silent: std::sync::atomic::AtomicBool,
    /// The last safety cycle's verdict on a full stop and the E-Stop clear it decided
    /// after, as one value so a reader never pairs a verdict with another cycle's
    /// count: [`NO_VERDICT`] before the first cycle, [`FULL_STOP`] while a full stop is
    /// demanded and after a panic or shutdown, `clears + 2` for no full stop on a cycle
    /// that sampled `clears` clears. Written by the safety loop every cycle, read by the
    /// device threads of the brake and the contactor bank.
    ///
    /// A full stop latches: it stands until a person resets after it, even once its
    /// cause has gone. See [`decide_full_stop`](Self::decide_full_stop).
    stop_verdict: std::sync::atomic::AtomicU64,
    /// The E-Stop clears the last cycle that demanded a full stop sampled, or
    /// [`u64::MAX`] after a panic or shutdown, which no reset outlasts. Written only
    /// where [`stop_verdict`](Self::stop_verdict) is.
    cut_clears: std::sync::atomic::AtomicU64,
    /// The brake's fault, encoded by [`BrakeFault::encode`]: written by the brake's
    /// device thread, read by the safety loop.
    brake_fault: std::sync::atomic::AtomicU8,
    /// A brake device is attached.
    brake_fitted: std::sync::atomic::AtomicBool,
    /// The brake attached reports its release switches.
    brake_switches_fitted: std::sync::atomic::AtomicBool,
    /// Start-up waits for the release switches to report the brake held.
    brake_hold_checked: std::sync::atomic::AtomicBool,
    /// Every brake last reported engaged, by its state and its release switch.
    brake_held: std::sync::atomic::AtomicBool,
    /// The start-up brake release test asks for the brakes released.
    brake_test_release: std::sync::atomic::AtomicBool,
    /// What the start-up brake release test runs on, when the model runs it.
    release_test: std::sync::OnceLock<ReleaseTestPlan>,
    /// How far from level the IMU last read the robot, in mrad, [`u32::MAX`] when
    /// it cannot tell.
    imu_tilt_mrad: std::sync::atomic::AtomicU32,
    /// A contactor bank is attached, which reports whether the main contactor is
    /// closed.
    contactor_fitted: std::sync::atomic::AtomicBool,
    /// The contactor bank attached has a main contactor.
    main_contactor_fitted: std::sync::atomic::AtomicBool,
    /// The contactor bank attached has a charge contactor whose auxiliary contact
    /// it reports.
    charge_aux_fitted: std::sync::atomic::AtomicBool,
    /// Start-up waits to see the main contactor open, asking for its cut when it
    /// finds it conducting.
    main_open_tested: std::sync::atomic::AtomicBool,
    /// The start-up check asks for the main contactor's cut.
    boot_cut: std::sync::atomic::AtomicBool,
    /// Every device is attached: no device is watched and no contactor bank fitted
    /// after this, so a contactor not fitted by now is one the robot does not have.
    /// See [`close_assembly`](Self::close_assembly).
    assembled: std::sync::atomic::AtomicBool,
    /// The protective-stop device attached tests itself: how long its result may take
    /// and when it first answered.
    self_test: std::sync::OnceLock<SelfTestWatch>,
    /// The steps of the start-up check the safety loop judges, as it last judged them:
    /// published by the safety loop every cycle, read by the control loop, which adds
    /// its own and says when the check is over.
    boot_check: crate::exchange::BroadcastHandle<SelfCheck>,
    judged: crate::exchange::BroadcastHandle<JudgedBy>,
    /// The start-up check's verdict as the safety loop last made it, with how many
    /// watched devices that check looked at, encoded by [`encode_boot`]. A device
    /// registered after the check makes it stale, so a verdict on fewer devices never
    /// lets the robot out of start-up.
    boot: std::sync::atomic::AtomicU16,
    /// Motion control needs the brake released: written by the control loop every tick,
    /// read by the brake's device thread.
    brake_release: std::sync::atomic::AtomicBool,
    /// Every brake reports released: written by the brake's device thread, read by the
    /// control loop.
    brakes_released: std::sync::atomic::AtomicBool,
    /// What the indicators show, encoded by [`encode_indicator`]: written by the control
    /// loop every tick, read by the indicator's device thread.
    indicator_mode: std::sync::atomic::AtomicU8,
    /// What the reset button has to show, encoded by [`encode_indicator`], or
    /// [`u8::MAX`] for nothing: it wins over [`indicator_mode`](Self::indicator_mode),
    /// since a person at the robot holds the button and reads the lights. Written by the
    /// control loop every tick.
    reset_shown: std::sync::atomic::AtomicU8,
    /// A PIO module is attached.
    pio_fitted: std::sync::atomic::AtomicBool,
    /// The PIO module's link as its last read heard it, encoded by [`encode_link`]:
    /// written by its device thread, read by the safety loop.
    pio_link: std::sync::atomic::AtomicU8,
    /// Whether a payload is moving in a handshake, written by the handshake's owner and
    /// read by the safety loop, which then stops the robot if the PIO link drops:
    /// [`TRANSFER_STILL`], [`TRANSFER_MOVING`], or the number of the handshake's report,
    /// among the work's, that it failed meanwhile ([`TRANSFER_FAILING`] until it has one).
    /// A report that a reset covers counts as still. One word, so no reset takes down a
    /// transfer or a report it does not cover.
    transfer: std::sync::atomic::AtomicU64,
    /// The equipment pauses the step of the handshake under way: written by the
    /// handshake, read by the safety loop.
    equipment_paused: std::sync::atomic::AtomicBool,
    /// The charge contactor stays closed for want of the charger's output read
    /// off: written by the charge, read by the safety loop.
    charger_live: std::sync::atomic::AtomicBool,
    /// The robot drives through a door that shows itself not open: written by the
    /// door pass, read by the safety loop.
    door_not_open: std::sync::atomic::AtomicBool,
    /// The last check after a charge could not see the charge contactor open:
    /// written by the handshake, read by the safety loop.
    contactor_open_unconfirmed: std::sync::atomic::AtomicBool,
    /// The last check of the steering after a charge could not be done or
    /// finished: written by the handshake, read by the safety loop.
    steer_check_unconfirmed: std::sync::atomic::AtomicBool,
    /// Every alarm the safety loop raised since the fleet link last took them: the
    /// loop runs faster than the control loop and the state frames sample, so an
    /// alarm that stood a cycle would otherwise never reach the fleet.
    raised_since: probe_robot::alarm::RaisedSince,
    /// The alarms the safety loop has standing as of its last cycle, for the fleet
    /// link. The standing alarms it otherwise reads come round through the control
    /// loop and the bridge cycles later; meanwhile a state frame after the one that
    /// took an alarm from [`Self::raised_since`] would carry none of it.
    safety_standing: probe_robot::alarm::LatestAlarms,
    /// The alarms the control loop has standing as of its last tick, its own among
    /// them, for the same reason.
    control_standing: probe_robot::alarm::LatestAlarms,
    /// For each [`WorkFault`], the number its latest report took among all work
    /// fault reports, 0 before any: its alarm stands until a reset covers it.
    work_faults: [std::sync::atomic::AtomicU64; WorkFault::ALL.len()],
    /// For each alarm the robot settles by standing at the entry node again, in
    /// [`entry_code`] order, the number its latest report took among all work fault
    /// reports, 0 before any.
    entry_reports: [std::sync::atomic::AtomicU64; ENTRY_SLOTS],
    /// Entry-node reports up to this number are settled: the handshake ended off
    /// the dock after them, its PIO lines dropped.
    stage_settled_through: std::sync::atomic::AtomicU64,
    /// For each entry-node alarm, the report the safety loop last raised it for,
    /// written by the safety loop alone: every report is raised at least once,
    /// however soon it is settled.
    entry_shown: [std::sync::atomic::AtomicU64; ENTRY_SLOTS],
    /// How short of memory the host runs, encoded by [`encode_host_memory`]: written by
    /// whoever reads the host, read by the safety loop.
    host_memory: std::sync::atomic::AtomicU8,
    /// Whether the host's memory went unreported: written by whoever reads the host,
    /// read by the safety loop.
    host_unreported: std::sync::atomic::AtomicBool,
    /// Which of the robot's own stores failed their last write, one bit each
    /// ([`DataStore`]): written by their writers, read by the safety loop.
    data_store: std::sync::atomic::AtomicU8,
    /// Whether the real-time threads keep running late: written by whoever reads their
    /// tick timing off the real-time path, read by the safety loop.
    rt_late: std::sync::atomic::AtomicBool,
    /// Whether the robot has been off its fleet's broker long enough to say so:
    /// written by the fleet link, read by the safety loop.
    fleet_link_lost: std::sync::atomic::AtomicBool,
    /// Whether the battery's level is still awaited: set from the start on a robot
    /// whose battery is a device, until the device gives its first frame, as the
    /// level before it is a placeholder. Written by the process and the device's
    /// thread, read by the control loop.
    battery_awaited: std::sync::atomic::AtomicBool,
    /// The battery's device answered once and is silent now: its last level grows old.
    /// Written by the safety loop, read by the control loop.
    battery_silent: std::sync::atomic::AtomicBool,
    /// The system panel's reset button as its last read saw it, in the low two bits: 0
    /// before a read or since the panel was lost, 1 released, 2 held. The bits above
    /// count the panel's losses, wrapping, so a reader that missed a short loss still
    /// sees one. Written by the panel's device thread alone, read by the control loop,
    /// which times the press.
    reset_button: std::sync::atomic::AtomicU8,
    /// A system panel is attached.
    panel_fitted: std::sync::atomic::AtomicBool,
    /// The charge sequence's request for the charge contactor: the request's number
    /// times two, plus one while it asks for the contactor closed. Written by the
    /// sequence's owner, read by the safety loop and the contactor bank's device
    /// thread. See [`want_charge`](Self::want_charge).
    charge_request: std::sync::atomic::AtomicU64,
    /// One past the number of the last request a full stop cut, or 0 for none:
    /// written by the safety loop as it decides, never lowered.
    charge_cut: std::sync::atomic::AtomicU64,
    /// A charger's contacts may be out against the robot. See
    /// [`hold_at_charger`](Self::hold_at_charger).
    at_charger: std::sync::atomic::AtomicBool,
}

/// How long a charge contactor may still conduct after the charge sequence let it
/// go, in ms, before it reads as stuck: the bank's device thread writes the opening
/// on its next cycle and the contacts part within the bank's own transition.
pub const CHARGE_RELEASE_GRACE_MS: u64 = 1_000;

/// The modes the control loop gives the indicators, one byte each. Anything else reads
/// back as [`IndicatorMode::Emergency`], the most cautious.
const INDICATOR_MODES: [IndicatorMode; 8] = [
    IndicatorMode::Off,
    IndicatorMode::Idle,
    IndicatorMode::Active,
    IndicatorMode::Warning,
    IndicatorMode::StartWarning,
    IndicatorMode::Emergency,
    IndicatorMode::ResetArmed,
    IndicatorMode::ResetRefused,
];

fn encode_boot(verdict: BootVerdict, covered: usize) -> u16 {
    let state = match verdict {
        BootVerdict::Pending => 0,
        BootVerdict::Passed => 1,
        BootVerdict::Failed => 2,
    };
    // Lossless: at most MAX_WATCHED_DEVICES devices.
    #[allow(clippy::cast_possible_truncation)]
    let covered = covered as u16;
    (covered << 2) | state
}

fn decode_boot(word: u16) -> (BootVerdict, usize) {
    let verdict = match word & 0b11 {
        1 => BootVerdict::Passed,
        2 => BootVerdict::Failed,
        _ => BootVerdict::Pending,
    };
    (verdict, usize::from(word >> 2))
}

fn encode_indicator(mode: IndicatorMode) -> u8 {
    // Lossless: the table has eight entries.
    #[allow(clippy::cast_possible_truncation)]
    INDICATOR_MODES
        .iter()
        .position(|m| *m == mode)
        .map_or(u8::MAX, |i| i as u8)
}

fn decode_indicator(byte: u8) -> IndicatorMode {
    INDICATOR_MODES
        .get(usize::from(byte))
        .copied()
        .unwrap_or(IndicatorMode::Emergency)
}

/// [`SafetyInputs`]' operating-switch bit: a device is fitted and the software switch is
/// refused.
const SWITCH_FITTED: u8 = 0x80;

/// [`SafetyInputs`]' reset-button bits: the button as read; the bits above count the
/// panel's losses.
const RESET_BUTTON_BITS: u8 = 0b11;

fn encode_mode(mode: RobotModeState) -> u8 {
    match mode {
        RobotModeState::Automatic => 0,
        RobotModeState::SemiAutomatic => 1,
        RobotModeState::Manual => 2,
        RobotModeState::Maintenance => 3,
        _ => 4,
    }
}

fn decode_mode(value: u8) -> RobotModeState {
    match value {
        0 => RobotModeState::Automatic,
        1 => RobotModeState::SemiAutomatic,
        2 => RobotModeState::Manual,
        3 => RobotModeState::Maintenance,
        _ => RobotModeState::Unknown,
    }
}

/// [`SafetyInputs`]' requested field set before the control loop has asked for one.
const NO_FIELD_SET: u16 = u16::MAX;

/// [`SafetyInputs`]' stop verdict before the safety loop's first cycle.
const NO_VERDICT: u64 = 0;

/// [`SafetyInputs`]' stop verdict while a full stop is demanded.
const FULL_STOP: u64 = 1;

/// [`SafetyInputs`]' PIO link as one byte: `0` before the module's first read.
fn encode_link(link: Option<PioLink>) -> u8 {
    match link {
        None => 0,
        Some(PioLink::Disconnected) => 1,
        Some(PioLink::Connecting) => 2,
        Some(PioLink::Connected) => 3,
    }
}

fn decode_link(byte: u8) -> Option<PioLink> {
    match byte {
        1 => Some(PioLink::Disconnected),
        2 => Some(PioLink::Connecting),
        3 => Some(PioLink::Connected),
        _ => None,
    }
}

/// Whether the worst grade changing from `was` to `now` takes the robot into or
/// out of a grade it stands under. A change among the grades it keeps driving
/// under is routine: a warning field is entered and left many times a minute
/// among other robots.
fn stands_across(was: Option<AlarmGrade>, now: Option<AlarmGrade>) -> bool {
    was.max(now) >= Some(AlarmGrade::Danger)
}

/// Logs the worst grade changing from `was` to `now`, for the audit trail: a
/// warning for a change that stands the robot or lets it go again
/// ([`stands_across`]), a debug line for the rest.
fn log_grade_change(was: Option<AlarmGrade>, now: Option<AlarmGrade>, soc: f32, estop: bool) {
    let stands = stands_across(was, now);
    // Permitted: a log subscriber formats on the heap.
    permit_alloc(|| {
        if stands {
            tracing::warn!(
                "SafetyThread: alarm transition {was:?} → {now:?} (soc={soc:.3}, estop={estop})"
            );
        } else {
            tracing::debug!(
                "SafetyThread: alarm transition {was:?} → {now:?} (soc={soc:.3}, estop={estop})"
            );
        }
    });
}

fn encode_host_memory(grade: Option<AlarmGrade>) -> u8 {
    match grade {
        None => 0,
        Some(AlarmGrade::Caution) => 1,
        Some(AlarmGrade::Warning) => 2,
        Some(_) => 3,
    }
}

fn decode_host_memory(byte: u8) -> Option<AlarmGrade> {
    match byte {
        1 => Some(AlarmGrade::Caution),
        2 => Some(AlarmGrade::Warning),
        3 => Some(AlarmGrade::Danger),
        _ => None,
    }
}

/// How many devices the safety thread can watch for silence.
pub const MAX_WATCHED_DEVICES: usize = 8;

// A start-up check names the devices it waits for by their place among the watched.
const _: () = assert!(MAX_WATCHED_DEVICES <= 8, "a DeviceSet holds eight places");

/// A device the safety thread watches: when its heartbeat stops for `stale_ms`, the
/// values it published are no longer the device's and `code` is raised.
///
/// Until its first answer the device is waited for, not lost: no code is raised for
/// up to `first_answer_ms` from when its power is up, and past that the robot faults
/// with its [`no_answer_code`](Self::no_answer_code) until restarted. See ADR-090.
#[derive(Debug, Clone)]
pub struct WatchedDevice {
    /// The device's name, for the log when it never answers.
    pub name: String,
    pub code: AlarmCode,
    pub heartbeat: Heartbeat,
    pub stale_ms: u32,
    pub first_answer_ms: u64,
    pub rail: PowerRail,
    /// For a device whose heartbeat beats on a good cycle that brought no frame: its
    /// first answer is its first report, not its first beat. `None` when every beat
    /// carries what the device reported.
    pub first_report: Option<FirstReport>,
}

impl WatchedDevice {
    /// The code raised when the device never answered in its first-answer time: the
    /// battery's own for its BMS, one for every other device.
    fn no_answer_code(&self) -> AlarmCode {
        if self.code == codes::BMS_COMMUNICATION_LOST {
            codes::BMS_NO_REPORT_AT_BOOT
        } else {
            codes::DEVICE_NO_ANSWER_AT_BOOT
        }
    }
}

/// That a device has published its first frame. The device thread marks it, the
/// safety loop reads it. Wait-free.
#[derive(Debug, Clone, Default)]
pub struct FirstReport(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl FirstReport {
    /// Marks the report, after the frame was published: whoever sees the mark sees
    /// the frame.
    pub(crate) fn mark(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }

    fn seen(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// How the safety loop times a protective-stop device's self test.
#[derive(Debug, Clone)]
pub(crate) struct SelfTestWatch {
    /// How long the result may take after the device's first answer, in ms.
    limit_ms: u64,
    /// The device's first frame is published.
    answered: FirstReport,
}

/// One of the stores the robot keeps on its own disk. See
/// [`SafetyInputs::set_data_store_failed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DataStore {
    /// The lifetime counters.
    Counters = 1,
    /// The mark that the robot stands docked.
    DockMarker = 2,
    /// What the robot reported of its work that must outlive the program.
    Frontier = 4,
    /// The settings the fleet set on the robot.
    Settings = 8,
}

/// What a person's reset covers: the E-Stop requests made and the work faults
/// reported by the time it was sent. A stop raised or a fault reported after
/// stands, however late the reset is carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetFrontier {
    /// E-Stop requests made.
    pub stops: u64,
    /// Work faults reported.
    pub work: u64,
}

/// A fault in the robot's work, at equipment or on its path, that leaves it stopped
/// for a person. See [`SafetyInputs::report_work_fault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkFault {
    /// The fork's lift stood short of the height the robot works a port at.
    LiftShort = 0,
    /// After a transfer without signals, the fork's payload sensor disagreed with
    /// the upstream.
    LoadMismatch = 1,
    /// A step timed out and the handshake ended with the robot still in the dock.
    HaltedInDock = 2,
    /// The robot met a leg of its path it cannot drive: its kinematics cannot hold
    /// the leg's heading, or it starts off heading wrong where it may not turn.
    LegUndrivable = 3,
    /// A precise leg ended off its line or its heading.
    LegMissed = 4,
    /// The robot strayed from a leg while driving it.
    LegDeviated = 5,
    /// The check after a charge found the charge contactor not open with its
    /// auxiliary contact agreeing.
    ChargeContactorNotOpen = 6,
    /// The check of the steering after a charge found a wheel or a switch not as
    /// asked.
    SteerCheckFailed = 7,
    /// A door pass failed with the robot inside the door.
    HaltedInDoor = 8,
}

impl WorkFault {
    const ALL: [Self; 9] = [
        Self::LiftShort,
        Self::LoadMismatch,
        Self::HaltedInDock,
        Self::LegUndrivable,
        Self::LegMissed,
        Self::LegDeviated,
        Self::ChargeContactorNotOpen,
        Self::SteerCheckFailed,
        Self::HaltedInDoor,
    ];

    /// The fault a leg the robot gave up on reports.
    #[must_use]
    pub fn of_leg(fault: probe_robot::LegFault) -> Self {
        match fault {
            probe_robot::LegFault::Kinematics
            | probe_robot::LegFault::NoTurn
            | probe_robot::LegFault::Curve => Self::LegUndrivable,
            probe_robot::LegFault::Missed => Self::LegMissed,
            probe_robot::LegFault::Deviated | probe_robot::LegFault::Aside => Self::LegDeviated,
        }
    }

    /// The alarm it raises.
    #[must_use]
    pub fn code(self) -> AlarmCode {
        match self {
            Self::LiftShort => codes::LIFT_HEIGHT_NOT_REACHED,
            Self::LoadMismatch => codes::TRANSFER_LOAD_MISMATCH,
            Self::HaltedInDock => codes::PIO_HALTED_IN_DOCK,
            Self::LegUndrivable => codes::PATH_LEG_UNDRIVABLE,
            Self::LegMissed => codes::PRECISE_LEG_MISSED,
            Self::LegDeviated => codes::PATH_DEVIATION,
            Self::ChargeContactorNotOpen => codes::CONTACTOR_AUX_FEEDBACK_MISMATCH,
            Self::SteerCheckFailed => codes::STEER_CHECK_FAILED,
            Self::HaltedInDoor => codes::PIO_HALTED_IN_DOOR,
        }
    }
}

/// The runs whose steps have timeout codes, in slot order.
const RUNS: [PioRun; 4] = [
    PioRun::Receive,
    PioRun::Deliver,
    PioRun::Charge,
    PioRun::Door,
];
/// One slot per step of each run.
const STAGE_TIMEOUTS: usize = RUNS.len() * PIO_STAGES;
/// The slot of `PAYLOAD_ABSENT_AT_PORT`, after the stage timeouts.
const PAYLOAD_ABSENT_SLOT: usize = STAGE_TIMEOUTS;
/// The alarms the robot settles by standing at the entry node again.
const ENTRY_SLOTS: usize = STAGE_TIMEOUTS + 1;

/// Where `run`'s slots start, in steps.
const fn run_slot(run: PioRun) -> usize {
    match run {
        PioRun::Receive => 0,
        PioRun::Deliver => 1,
        PioRun::Charge => 2,
        PioRun::Door => 3,
    }
}

/// The code of entry-node slot `slot`.
#[expect(
    clippy::expect_used,
    reason = "a slot below STAGE_TIMEOUTS names a run and a stage below PIO_STAGES"
)]
fn entry_code(slot: usize) -> AlarmCode {
    if slot == PAYLOAD_ABSENT_SLOT {
        return codes::PAYLOAD_ABSENT_AT_PORT;
    }
    probe_robot::alarm::pio_stage_timeout(RUNS[slot / PIO_STAGES], slot % PIO_STAGES)
        .expect("every slot has a code")
}

/// Which power a device runs on, which says when its first-answer time starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerRail {
    /// Powered with the robot's computer: its time starts when the robot starts.
    #[default]
    Control,
    /// Powered behind the main contactor, which a person closes with the reset
    /// button: its time starts when the contactor is reported closed. On a robot
    /// without a contactor device to report it, when the devices are assembled: until
    /// then a contactor may only not be attached yet.
    MainContactor,
}

/// The start-up check's verdict on the devices watched: every one answered, one
/// never did in its time, or still waiting. See [`SafetyInputs::boot_verdict`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootVerdict {
    Pending,
    Passed,
    Failed,
}

/// The writing ends of a [`SafetyInputs`]: whoever holds them publishes the
/// battery and contactor snapshots. Wait-free, no lock.
///
/// Each end has one writer. A BMS or contactor device takes its end out
/// ([`Self::take_battery`], [`Self::take_contactor`]); publishing through a taken end
/// here does nothing, so a simulated level cannot overwrite a device's frames.
pub struct SafetyFeeds {
    battery: Option<crate::exchange::BroadcastWriter<BatteryStatus>>,
    contactor: Option<crate::exchange::BroadcastWriter<ContactorBankStatus>>,
    fields: Option<crate::exchange::BroadcastWriter<ProtectiveFieldStatus>>,
    /// The safety loop's, taken as it is spawned.
    boot_check: Option<crate::exchange::BroadcastWriter<SelfCheck>>,
    judge: Option<Judge>,
}

/// The battery end of [`SafetyFeeds`], held by a BMS device thread.
pub struct BatteryFeed(crate::exchange::BroadcastWriter<BatteryStatus>);

impl BatteryFeed {
    /// Publish a battery snapshot converted from a BMS frame.
    pub fn publish(&mut self, status: BatteryStatus) {
        self.0.publish(status);
    }
}

/// The field end of [`SafetyFeeds`], held by a protective-stop device thread.
pub struct FieldFeed(crate::exchange::BroadcastWriter<ProtectiveFieldStatus>);

impl FieldFeed {
    /// Publish what the protective-stop device last reported.
    pub fn publish(&mut self, status: ProtectiveFieldStatus) {
        self.0.publish(status);
    }
}

/// The contactor end of [`SafetyFeeds`], held by a contactor device thread.
pub struct ContactorFeed(crate::exchange::BroadcastWriter<ContactorBankStatus>);

impl ContactorFeed {
    /// Publish a contactor bank snapshot converted from a controller frame.
    pub fn publish(&mut self, status: ContactorBankStatus) {
        self.0.publish(status);
    }
}

/// The safety loop's own ends: its read slots, and the writer of the start-up check's
/// steps.
pub(crate) struct SafetyReaders {
    battery: crate::exchange::Subscriber<BatteryStatus>,
    contactor: crate::exchange::Subscriber<ContactorBankStatus>,
    fields: crate::exchange::Subscriber<ProtectiveFieldStatus>,
    boot_check: crate::exchange::BroadcastWriter<SelfCheck>,
    judged: crate::exchange::Subscriber<JudgedBy>,
}

/// Reader slots each input keeps beside its peek slot: the safety loop's.
const INPUT_READERS: usize = 1;

impl SafetyInputs {
    /// Construct with an initial scalar `SoC`, returning the inputs and the
    /// feeds that publish into them. Other `BMS` / contactor fields start at
    /// the permissive [`BatteryStatus::UNKNOWN`] /
    /// [`ContactorBankStatus::UNKNOWN`] baselines so safety degrades
    /// gracefully before any real telemetry frame arrives.
    #[must_use]
    pub fn new(initial_battery: f64) -> (Self, SafetyFeeds) {
        let battery =
            crate::exchange::broadcast(battery_status_from_scalar(initial_battery), INPUT_READERS);
        let contactor = crate::exchange::broadcast(ContactorBankStatus::UNKNOWN, INPUT_READERS);
        let fields = crate::exchange::broadcast(ProtectiveFieldStatus::UNKNOWN, INPUT_READERS);
        // One reader: the control loop.
        let boot_check = crate::exchange::broadcast(SelfCheck::new(CheckOccasion::Boot), 1);
        // Two readers: the safety loop and the control loop.
        let judge = Judge::new(JudgedBy::default(), 2);
        (
            Self {
                battery: battery.handle(),
                contactor: contactor.handle(),
                estop_requests: std::sync::atomic::AtomicU64::new(0),
                estop_cleared_through: std::sync::atomic::AtomicU64::new(0),
                estop_clears: std::sync::atomic::AtomicU64::new(0),
                resets: std::sync::atomic::AtomicU64::new(0),
                work_reports: std::sync::atomic::AtomicU64::new(0),
                work_cleared_through: std::sync::atomic::AtomicU64::new(0),
                watched: std::array::from_fn(|_| std::sync::OnceLock::new()),
                fields: fields.handle(),
                requested_field_set: std::sync::atomic::AtomicU16::new(NO_FIELD_SET),
                operating_switch: std::sync::atomic::AtomicU8::new(encode_mode(
                    RobotModeState::Automatic,
                )),
                switch_silent: std::sync::atomic::AtomicBool::new(false),
                stop_verdict: std::sync::atomic::AtomicU64::new(NO_VERDICT),
                cut_clears: std::sync::atomic::AtomicU64::new(0),
                brake_fault: std::sync::atomic::AtomicU8::new(BrakeFault::None.encode()),
                brake_fitted: std::sync::atomic::AtomicBool::new(false),
                brake_switches_fitted: std::sync::atomic::AtomicBool::new(false),
                brake_hold_checked: std::sync::atomic::AtomicBool::new(false),
                brake_held: std::sync::atomic::AtomicBool::new(false),
                brake_test_release: std::sync::atomic::AtomicBool::new(false),
                release_test: std::sync::OnceLock::new(),
                imu_tilt_mrad: std::sync::atomic::AtomicU32::new(u32::MAX),
                contactor_fitted: std::sync::atomic::AtomicBool::new(false),
                main_contactor_fitted: std::sync::atomic::AtomicBool::new(false),
                charge_aux_fitted: std::sync::atomic::AtomicBool::new(false),
                main_open_tested: std::sync::atomic::AtomicBool::new(false),
                boot_cut: std::sync::atomic::AtomicBool::new(false),
                assembled: std::sync::atomic::AtomicBool::new(false),
                self_test: std::sync::OnceLock::new(),
                boot_check: boot_check.handle(),
                judged: judge.handle(),
                boot: std::sync::atomic::AtomicU16::new(encode_boot(BootVerdict::Pending, 0)),
                brake_release: std::sync::atomic::AtomicBool::new(false),
                brakes_released: std::sync::atomic::AtomicBool::new(false),
                reset_shown: std::sync::atomic::AtomicU8::new(u8::MAX),
                indicator_mode: std::sync::atomic::AtomicU8::new(encode_indicator(
                    IndicatorMode::Idle,
                )),
                pio_fitted: std::sync::atomic::AtomicBool::new(false),
                pio_link: std::sync::atomic::AtomicU8::new(encode_link(None)),
                transfer: std::sync::atomic::AtomicU64::new(TRANSFER_STILL),
                equipment_paused: std::sync::atomic::AtomicBool::new(false),
                charger_live: std::sync::atomic::AtomicBool::new(false),
                door_not_open: std::sync::atomic::AtomicBool::new(false),
                contactor_open_unconfirmed: std::sync::atomic::AtomicBool::new(false),
                steer_check_unconfirmed: std::sync::atomic::AtomicBool::new(false),
                raised_since: probe_robot::alarm::RaisedSince::default(),
                safety_standing: probe_robot::alarm::LatestAlarms::default(),
                control_standing: probe_robot::alarm::LatestAlarms::default(),
                work_faults: Default::default(),
                entry_reports: std::array::from_fn(|_| std::sync::atomic::AtomicU64::new(0)),
                stage_settled_through: std::sync::atomic::AtomicU64::new(0),
                entry_shown: std::array::from_fn(|_| std::sync::atomic::AtomicU64::new(0)),
                host_memory: std::sync::atomic::AtomicU8::new(encode_host_memory(None)),
                host_unreported: std::sync::atomic::AtomicBool::new(false),
                data_store: std::sync::atomic::AtomicU8::new(0),
                rt_late: std::sync::atomic::AtomicBool::new(false),
                fleet_link_lost: std::sync::atomic::AtomicBool::new(false),
                battery_awaited: std::sync::atomic::AtomicBool::new(false),
                battery_silent: std::sync::atomic::AtomicBool::new(false),
                reset_button: std::sync::atomic::AtomicU8::new(0),
                panel_fitted: std::sync::atomic::AtomicBool::new(false),
                charge_request: std::sync::atomic::AtomicU64::new(0),
                charge_cut: std::sync::atomic::AtomicU64::new(0),
                at_charger: std::sync::atomic::AtomicBool::new(false),
            },
            SafetyFeeds {
                battery: Some(battery),
                contactor: Some(contactor),
                fields: Some(fields),
                boot_check: Some(boot_check),
                judge: Some(judge),
            },
        )
    }

    /// Watches a device for silence. Returns `false` when every slot is taken or the
    /// devices are already assembled.
    pub fn watch_device(&self, device: WatchedDevice) -> bool {
        if self.is_assembled() {
            return false;
        }
        let mut device = Some(device);
        for slot in &self.watched {
            if let Some(d) = device.take()
                && let Err(d) = slot.set(d)
            {
                device = Some(d);
            }
        }
        device.is_none()
    }

    /// The safety loop's ends, writing the start-up check through `boot_check`, or
    /// `None` if its read slots are already taken.
    pub(crate) fn readers(
        &self,
        boot_check: crate::exchange::BroadcastWriter<SelfCheck>,
    ) -> Option<SafetyReaders> {
        Some(SafetyReaders {
            battery: self.battery.subscribe()?,
            contactor: self.contactor.subscribe()?,
            fields: self.fields.subscribe()?,
            boot_check,
            judged: self.judged.subscribe()?,
        })
    }

    /// Reads what the loops judge by.
    #[must_use]
    pub fn judged(&self) -> Judged {
        Judged::new(self.judged.clone())
    }

    /// The control loop's read slot for what it judges by, or `None` if it is already
    /// taken.
    pub(crate) fn judged_reader(&self) -> Option<crate::exchange::Subscriber<JudgedBy>> {
        self.judged.subscribe()
    }

    /// The control loop's read slot for the start-up check's steps, or `None` if it is
    /// already taken.
    pub(crate) fn boot_check_reader(&self) -> Option<crate::exchange::Subscriber<SelfCheck>> {
        self.boot_check.subscribe()
    }

    /// Marks the protective-stop device attached as one that tests itself: start-up
    /// waits for the result `limit_ms` from the device's first answer, which
    /// `answered` marks, and shows the test as a step of its check. `false` when one
    /// is already marked.
    pub(crate) fn fit_self_test(&self, limit_ms: u64, answered: FirstReport) -> bool {
        self.self_test
            .set(SelfTestWatch { limit_ms, answered })
            .is_ok()
    }

    /// The name of the device watched at `place`, the place a start-up check's
    /// [`DeviceSet`] names it by; `None` for a place nothing is watched at.
    #[must_use]
    pub fn watched_name(&self, place: usize) -> Option<&str> {
        self.watched
            .get(place)
            .and_then(std::sync::OnceLock::get)
            .map(|device| device.name.as_str())
    }

    /// Read the latest protective-stop device report once.
    #[must_use]
    pub fn field_status(&self) -> ProtectiveFieldStatus {
        self.fields.peek()
    }

    /// Asks the safety scanner for field set `set` (`None` asks for nothing).
    /// Wait-free; the control loop writes it every tick.
    pub fn request_field_set(&self, set: Option<u8>) {
        self.requested_field_set.store(
            set.map_or(NO_FIELD_SET, u16::from),
            std::sync::atomic::Ordering::Release,
        );
    }

    /// The mode the operating switch selects, `Unknown` while the switch is silent (see
    /// `OPERATING_SWITCH_COMM_LOSS`). `Automatic` for a robot without a switch until its
    /// software switch is turned.
    #[must_use]
    pub fn operating_mode(&self) -> RobotModeState {
        if self
            .switch_silent
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return RobotModeState::Unknown;
        }
        decode_mode(
            self.operating_switch
                .load(std::sync::atomic::Ordering::Acquire)
                & !SWITCH_FITTED,
        )
    }

    /// Turns the software switch of a robot without an operating-switch device. Returns
    /// `false`, changing nothing, when a device is fitted: the switch a person turned on
    /// the robot wins.
    pub fn set_software_switch(&self, position: SwitchPosition) -> bool {
        self.set_software_switch_between(position, || {})
    }

    /// [`set_software_switch`](Self::set_software_switch) with `between` run after each
    /// read and before its compare-exchange, so a test can fit a device in that gap.
    fn set_software_switch_between(
        &self,
        position: SwitchPosition,
        mut between: impl FnMut(),
    ) -> bool {
        use std::sync::atomic::Ordering;
        let mode = encode_mode(RobotModeState::from_switch(Some(position)));
        let mut current = self.operating_switch.load(Ordering::Acquire);
        loop {
            if current & SWITCH_FITTED != 0 {
                return false;
            }
            between();
            match self.operating_switch.compare_exchange_weak(
                current,
                mode,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return true,
                Err(now) => current = now,
            }
        }
    }

    /// Marks an operating-switch device as fitted; the mode is unknown until it is read.
    pub(crate) fn fit_switch(&self) -> bool {
        self.operating_switch
            .fetch_update(
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
                |current| {
                    (current & SWITCH_FITTED == 0)
                        .then_some(SWITCH_FITTED | encode_mode(RobotModeState::Unknown))
                },
            )
            .is_ok()
    }

    /// Records what the fitted switch reads.
    pub(crate) fn store_switch(&self, position: Option<SwitchPosition>) {
        self.operating_switch.store(
            SWITCH_FITTED | encode_mode(RobotModeState::from_switch(position)),
            std::sync::atomic::Ordering::Release,
        );
    }

    /// A safety cycle's verdict: a full stop demanded (`true`) or not (`false`), decided
    /// on a cycle that sampled `clears` E-Stop clears.
    ///
    /// A full stop stands until a cycle that sampled a reset made after it demands none.
    /// A cause that goes away on its own (a sensor's E-Stop input released, an emergency
    /// alarm that no longer holds) does not lift it: until a person resets, the brake
    /// stays held and the main contactor's cut stays asked for. A reset while the cause
    /// still stands lifts nothing either, because the cycle that sees the cause again
    /// becomes the one a reset must follow. Called by the safety loop alone.
    ///
    /// A verdict that demands a full stop, and the one that lifts it, cut the charge
    /// request standing then, before the verdict is published: the cut does not wait
    /// on the contactor bank's device thread reading the full stop, which a slow or
    /// reconnecting device would miss, and a request asked while the stop stood is
    /// cut with it.
    pub(crate) fn decide_full_stop(&self, full_stop: bool, clears: u64) {
        use std::sync::atomic::Ordering;
        let was_stopped = self.stop_verdict.load(Ordering::Acquire) == FULL_STOP;
        let verdict = if full_stop {
            self.cut_clears.store(clears, Ordering::Release);
            FULL_STOP
        } else if self.stop_verdict.load(Ordering::Acquire) == FULL_STOP
            && clears <= self.cut_clears.load(Ordering::Acquire)
        {
            FULL_STOP
        } else {
            clears.saturating_add(2)
        };
        if verdict == FULL_STOP || was_stopped {
            self.cut_charge();
        }
        self.stop_verdict.store(verdict, Ordering::Release);
    }

    /// Cuts the charge request standing now, if any. Request numbers only grow, so
    /// the cut never moves back to an older request.
    fn cut_charge(&self) {
        use std::sync::atomic::Ordering;
        let request = self.charge_request.load(Ordering::Acquire);
        if request & 1 == 1 {
            self.charge_cut
                .fetch_max((request >> 1) + 1, Ordering::AcqRel);
        }
    }

    /// Demands a full stop whatever the last cycle decided, for good: a panic, or
    /// shutdown, after which the loop decides no more.
    pub(crate) fn demand_full_stop(&self) {
        self.cut_clears
            .store(u64::MAX, std::sync::atomic::Ordering::Release);
        self.cut_charge();
        self.stop_verdict
            .store(FULL_STOP, std::sync::atomic::Ordering::Release);
    }

    /// Whether safety lets the robot run: the last cycle demanded no full stop and
    /// sampled the latest E-Stop clear. A cycle from before a clear grants nothing, so
    /// after a reset the brake stays held and a cut stays asked for until a cycle has
    /// graded the robot again.
    pub(crate) fn run_permitted(&self) -> bool {
        // The verdict before the clears: a clear landing between the two loads can only
        // make the answer `false`. A verdict of `clears + 2` exceeds `n + 1` for every
        // count `n` up to the one its cycle sampled; the two markers exceed none.
        let verdict = self.stop_verdict.load(std::sync::atomic::Ordering::Acquire);
        verdict > self.estop_clears().saturating_add(1)
    }

    /// Whether the main contactor's cut is to be asked for (`Some(true)`) or withdrawn
    /// (`Some(false)`), or `None` to keep the last request: no cycle has decided yet, or
    /// the last one sampled the E-Stop clears from before the latest reset. Keeping it
    /// there means a reset with nothing standing does not cut the drive's power for a
    /// cycle, and a reset with a cut standing withdraws it only on a fresh verdict.
    ///
    /// The start-up check of the main contactor asks for the cut too, without a full
    /// stop: the one cut the robot asks for outside one. See ADR-090.
    pub(crate) fn main_cut_wanted(&self) -> Option<bool> {
        if self.boot_cut.load(std::sync::atomic::Ordering::Acquire) {
            return Some(true);
        }
        match self.stop_verdict.load(std::sync::atomic::Ordering::Acquire) {
            NO_VERDICT => None,
            FULL_STOP => Some(true),
            verdict if verdict > self.estop_clears().saturating_add(1) => Some(false),
            _ => None,
        }
    }

    /// Records the fault the brake's telemetry last reported.
    pub(crate) fn store_brake_fault(&self, fault: BrakeFault) {
        self.brake_fault
            .store(fault.encode(), std::sync::atomic::Ordering::Release);
    }

    /// The fault the brake's telemetry last reported.
    pub(crate) fn brake_fault(&self) -> BrakeFault {
        BrakeFault::decode(self.brake_fault.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Records what the indicators are to show.
    pub(crate) fn show(&self, mode: IndicatorMode) {
        self.indicator_mode
            .store(encode_indicator(mode), std::sync::atomic::Ordering::Release);
    }

    /// What the reset button has to show, `None` for nothing.
    pub(crate) fn show_reset(&self, mode: Option<IndicatorMode>) {
        self.reset_shown.store(
            mode.map_or(u8::MAX, encode_indicator),
            std::sync::atomic::Ordering::Release,
        );
    }

    /// What the indicators are to show.
    pub(crate) fn indicator_mode(&self) -> IndicatorMode {
        let reset = self.reset_shown.load(std::sync::atomic::Ordering::Acquire);
        if reset != u8::MAX {
            return decode_indicator(reset);
        }
        decode_indicator(
            self.indicator_mode
                .load(std::sync::atomic::Ordering::Acquire),
        )
    }

    /// Motion control asks for the brake released (`true`) or held (`false`).
    pub(crate) fn want_brake_released(&self, release: bool) {
        self.brake_release
            .store(release, std::sync::atomic::Ordering::Release);
    }

    /// Whether motion control asks for the brake released.
    pub(crate) fn brake_release_wanted(&self) -> bool {
        self.brake_release
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Records whether every brake last reported released.
    pub(crate) fn store_brakes_released(&self, released: bool) {
        self.brakes_released
            .store(released, std::sync::atomic::Ordering::Release);
    }

    /// Whether every brake last reported released, `None` without a brake device.
    pub(crate) fn brake_report(&self) -> Option<bool> {
        self.brake_fitted
            .load(std::sync::atomic::Ordering::Acquire)
            .then(|| {
                self.brakes_released
                    .load(std::sync::atomic::Ordering::Acquire)
            })
    }

    /// Marks a brake device as attached; `false` when one already is.
    pub(crate) fn fit_brake(&self) -> bool {
        !self
            .brake_fitted
            .swap(true, std::sync::atomic::Ordering::AcqRel)
    }

    /// Records whether the brake attached reports its release switches.
    pub(crate) fn note_brake_switches(&self, fitted: bool) {
        self.brake_switches_fitted
            .store(fitted, std::sync::atomic::Ordering::Release);
    }

    /// Whether a brake that reports its release switches is attached.
    pub(crate) fn brake_switches_fitted(&self) -> bool {
        self.brake_fitted.load(std::sync::atomic::Ordering::Acquire)
            && self
                .brake_switches_fitted
                .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Has start-up wait for the brake's release switches to report it held.
    pub(crate) fn check_brake_hold(&self) {
        self.brake_hold_checked
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Records whether every brake last reported engaged by its release switch.
    pub(crate) fn store_brake_held(&self, held: bool) {
        self.brake_held
            .store(held, std::sync::atomic::Ordering::Release);
    }

    /// Whether start-up waits for the brake's release switches to report it held.
    pub(crate) fn brake_hold_is_checked(&self) -> bool {
        self.brake_hold_checked
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Whether every brake last reported engaged by its release switch.
    pub(crate) fn brake_held(&self) -> bool {
        self.brake_held.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The start-up brake release test asks for the brakes released (`true`) or
    /// held. Safety's hold still wins.
    fn ask_brake_test_release(&self, release: bool) {
        self.brake_test_release
            .store(release, std::sync::atomic::Ordering::Release);
    }

    /// Whether the start-up brake release test asks for the brakes released.
    pub(crate) fn brake_test_release_asked(&self) -> bool {
        self.brake_test_release
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Has start-up run the brake release test on `plan`; `false` when it already
    /// does.
    pub(crate) fn plan_release_test(&self, plan: ReleaseTestPlan) -> bool {
        self.release_test.set(plan).is_ok()
    }

    /// Records how far from level the IMU reads the robot, in rad; `None` when it
    /// cannot tell.
    pub(crate) fn store_imu_tilt(&self, tilt_rad: Option<f64>) {
        // Saturating: a tilt is at most pi, a few thousand mrad.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let mrad = tilt_rad.map_or(u32::MAX, |rad| {
            (rad * 1000.0).round().clamp(0.0, 4.0e3) as u32
        });
        self.imu_tilt_mrad
            .store(mrad, std::sync::atomic::Ordering::Release);
    }

    /// How far from level the IMU last read the robot, in rad.
    pub(crate) fn imu_tilt(&self) -> Option<f64> {
        let mrad = self
            .imu_tilt_mrad
            .load(std::sync::atomic::Ordering::Acquire);
        (mrad != u32::MAX).then(|| f64::from(mrad) / 1000.0)
    }

    /// Marks a system panel as attached; `false` when one already is.
    pub(crate) fn fit_panel(&self) -> bool {
        !self
            .panel_fitted
            .swap(true, std::sync::atomic::Ordering::AcqRel)
    }

    /// Records the reset button as the panel's last read saw it.
    pub(crate) fn store_reset_button(&self, pressed: Option<bool>) {
        let button = match pressed {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        // The panel's device thread is the only writer, so the losses read here stand.
        let losses =
            self.reset_button.load(std::sync::atomic::Ordering::Relaxed) & !RESET_BUTTON_BITS;
        self.reset_button
            .store(losses | button, std::sync::atomic::Ordering::Release);
    }

    /// Records that the panel's last read is no longer current: a cycle failed or it is
    /// not connected. The button reads `None` until the next good read.
    pub(crate) fn lose_reset_button(&self) {
        let losses = (self.reset_button.load(std::sync::atomic::Ordering::Relaxed)
            & !RESET_BUTTON_BITS)
            .wrapping_add(RESET_BUTTON_BITS + 1);
        self.reset_button
            .store(losses, std::sync::atomic::Ordering::Release);
    }

    /// The reset button as the panel's last read saw it, `None` before a read, since the
    /// panel was lost or without a panel; and the panel's losses so far, wrapping, which
    /// a reader compares with the last it saw. Wait-free.
    pub(crate) fn reset_button(&self) -> (Option<bool>, u8) {
        let byte = self.reset_button.load(std::sync::atomic::Ordering::Acquire);
        let pressed = match byte & RESET_BUTTON_BITS {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        };
        (pressed, byte >> 2)
    }

    /// Marks a contactor bank as attached.
    pub(crate) fn fit_contactor(&self) {
        self.contactor_fitted
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Records whether the contactor bank attached has a main contactor.
    pub(crate) fn note_main_contactor(&self, fitted: bool) {
        self.main_contactor_fitted
            .store(fitted, std::sync::atomic::Ordering::Release);
    }

    /// Records whether the contactor bank attached reports its charge contactor's
    /// auxiliary contact.
    pub(crate) fn note_charge_aux(&self, fitted: bool) {
        self.charge_aux_fitted
            .store(fitted, std::sync::atomic::Ordering::Release);
    }

    /// Whether a contactor bank is attached that reports its charge contactor's
    /// auxiliary contact.
    pub(crate) fn charge_aux_fitted(&self) -> bool {
        self.contactor_fitted
            .load(std::sync::atomic::Ordering::Acquire)
            && self
                .charge_aux_fitted
                .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Whether a contactor bank with a main contactor is attached.
    pub(crate) fn main_contactor_fitted(&self) -> bool {
        self.contactor_fitted
            .load(std::sync::atomic::Ordering::Acquire)
            && self
                .main_contactor_fitted
                .load(std::sync::atomic::Ordering::Acquire)
    }

    /// Has start-up wait to see the main contactor open.
    pub(crate) fn test_main_open(&self) {
        self.main_open_tested
            .store(true, std::sync::atomic::Ordering::Release);
    }

    fn ask_boot_cut(&self, cut: bool) {
        self.boot_cut
            .store(cut, std::sync::atomic::Ordering::Release);
    }

    /// Ends the assembly: from here no device is watched and no contactor bank fitted,
    /// and a device behind the main contactor of a robot without one is timed from
    /// the next check. Called by whoever attaches the devices, after the last one.
    pub(crate) fn close_assembly(&self) {
        self.assembled
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// Every device is attached. See [`close_assembly`](Self::close_assembly).
    pub(crate) fn is_assembled(&self) -> bool {
        self.assembled.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The start-up check's verdict on every device registered so far: `Pending` when
    /// the last verdict covered fewer. Wait-free.
    #[must_use]
    pub fn boot_verdict(&self) -> BootVerdict {
        let (verdict, covered) = decode_boot(self.boot.load(std::sync::atomic::Ordering::Acquire));
        if verdict == BootVerdict::Passed && covered < self.watched_count() {
            BootVerdict::Pending
        } else {
            verdict
        }
    }

    /// Records the start-up check's verdict with the number of watched devices that
    /// check looked at: counting them again here would credit the verdict with a
    /// device registered after the check.
    pub(crate) fn record_boot(&self, verdict: BootVerdict, covered: usize) {
        self.boot.store(
            encode_boot(verdict, covered),
            std::sync::atomic::Ordering::Release,
        );
    }

    fn watched_count(&self) -> usize {
        self.watched
            .iter()
            .filter(|slot| slot.get().is_some())
            .count()
    }

    /// Marks a PIO module as attached; `false` when one already is.
    pub(crate) fn fit_pio(&self) -> bool {
        !self
            .pio_fitted
            .swap(true, std::sync::atomic::Ordering::AcqRel)
    }

    /// Records the PIO link the module's last read heard.
    pub(crate) fn store_pio_link(&self, link: Option<PioLink>) {
        self.pio_link
            .store(encode_link(link), std::sync::atomic::Ordering::Release);
    }

    /// The PIO link the module's last read heard; `None` before its first read.
    pub(crate) fn pio_link(&self) -> Option<PioLink> {
        decode_link(self.pio_link.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Says whether a payload is moving in a handshake. A payload no longer moving also
    /// ends a reported transfer fault.
    pub fn set_transferring(&self, transferring: bool) {
        use std::sync::atomic::Ordering;
        if !transferring {
            self.transfer.store(TRANSFER_STILL, Ordering::Release);
            return;
        }
        let begins = |word| (!self.moves(word)).then_some(TRANSFER_MOVING);
        let _ = self
            .transfer
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, begins);
    }

    /// Whether `word`, read from [`transfer`](Self::transfer), says a payload is moving: a
    /// failure that a reset covers no longer does.
    fn moves(&self, word: u64) -> bool {
        match word {
            TRANSFER_STILL => false,
            TRANSFER_MOVING | TRANSFER_FAILING => true,
            report => {
                report
                    > self
                        .work_cleared_through
                        .load(std::sync::atomic::Ordering::Acquire)
            }
        }
    }

    /// Whether a payload is moving in a handshake.
    #[must_use]
    pub fn is_transferring(&self) -> bool {
        self.moves(self.transfer.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Reports a handshake that failed while its payload moved. The robot stops as in an
    /// E-Stop until a person resets after the report, which says they have seen to the
    /// payload: from then it no longer counts as moving. A reset sent before the report
    /// and carried out after it leaves the fault standing. Wait-free.
    pub fn report_transfer_fault(&self) {
        use std::sync::atomic::Ordering;
        // Standing before it is numbered: a reset that covers its number was sent with the
        // fault to be seen.
        self.transfer.store(TRANSFER_FAILING, Ordering::Release);
        let report = self
            .work_reports
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        let _ = self.transfer.compare_exchange(
            TRANSFER_FAILING,
            report,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Says whether the equipment pauses the step of the handshake under way: while it
    /// does, the safety loop raises `EQUIPMENT_PAUSED`. Wait-free.
    pub fn set_equipment_paused(&self, paused: bool) {
        self.equipment_paused
            .store(paused, std::sync::atomic::Ordering::Release);
    }

    /// Says whether the charge contactor stays closed for want of the charger's
    /// output read off: while it does, the safety loop raises
    /// `CHARGER_OUTPUT_NOT_OFF`, a grade short of a full stop, which would open the
    /// contactor under power. Wait-free.
    pub fn set_charger_live(&self, live: bool) {
        self.charger_live
            .store(live, std::sync::atomic::Ordering::Release);
    }

    /// Says whether the robot drives through a door that shows itself not open:
    /// while it does, the safety loop raises `DOOR_NOT_OPEN_ON_PASS`, which pauses
    /// the robot. Wait-free.
    pub fn set_door_not_open(&self, shut: bool) {
        self.door_not_open
            .store(shut, std::sync::atomic::Ordering::Release);
    }

    /// Says whether the last check after a charge could not see the charge
    /// contactor open: while it could not, the safety loop raises
    /// `CONTACTOR_OPEN_UNCONFIRMED`. A reset does not clear it; a later check that
    /// sees the contactor open does. Wait-free.
    pub fn set_contactor_open_unconfirmed(&self, unconfirmed: bool) {
        self.contactor_open_unconfirmed
            .store(unconfirmed, std::sync::atomic::Ordering::Release);
    }

    /// Says whether the last check of the steering after a charge could not be done
    /// or finished: while it could not, the safety loop raises
    /// `STEER_CHECK_UNCONFIRMED`. A reset does not clear it; a later check that
    /// passes does. Wait-free.
    pub fn set_steer_check_unconfirmed(&self, unconfirmed: bool) {
        self.steer_check_unconfirmed
            .store(unconfirmed, std::sync::atomic::Ordering::Release);
    }

    /// Every alarm the safety loop or the control loop raised since the last take,
    /// though it may be down again: for the fleet's state frames, so that one which
    /// stood a single cycle is still reported once. One reader takes them. Wait-free.
    ///
    /// Raised means risen: an alarm that stood on from before the take is not among
    /// them. The frames carry the standing ones by [`Self::standing_now`], and one
    /// lowered after it stood across a frame must not be carried on as raised once
    /// more, or the next frame reads as the last and its going down waits for the
    /// heartbeat.
    pub fn take_raised_since(&self) -> ActiveAlarms {
        self.raised_since.take()
    }

    /// Keeps the alarms the control loop has standing, its own raised after the
    /// safety snapshot among them, as its standing ones for [`Self::standing_now`],
    /// and adds those that rose since its last tick to those
    /// [`take_raised_since`](Self::take_raised_since) gives. Wait-free.
    pub(crate) fn note_raised(&self, alarms: &ActiveAlarms) {
        // The control loop alone stores them, so the load is its own last tick's.
        self.raised_since
            .add(&alarms.without(&self.control_standing.load()));
        self.control_standing.store(alarms);
    }

    /// Keeps the alarms the safety loop let through this cycle as its standing
    /// ones, and those that rose since its last cycle among those raised since the
    /// last take. Wait-free.
    fn note_safety_alarms(&self, alarms: &ActiveAlarms) {
        // The safety loop alone stores them, so the load is its own last cycle's.
        self.raised_since
            .add(&alarms.without(&self.safety_standing.load()));
        self.safety_standing.store(alarms);
    }

    /// The alarms the safety loop and the control loop have standing as of their
    /// last cycles, read without taking them: a state frame carries them however
    /// many frames go out before the standing alarms come round through the bridge.
    ///
    /// What the robot's work has reported stands here from the moment it is
    /// reported, not from the safety loop's next cycle: a work that fails reports
    /// and ends in the same control tick, and the frame saying it ended, and the
    /// admission of the next work, must not read the robot as idle with nothing
    /// standing. Those codes show here without the safety loop's debounce, the
    /// side that holds work back sooner. Wait-free.
    pub fn standing_now(&self) -> ActiveAlarms {
        let mut alarms = self.safety_standing.load();
        alarms.union(&self.control_standing.load());
        self.raise_reported_work(&mut alarms);
        alarms
    }

    /// Raises what the robot's work has reported and nothing a person has cleared
    /// or the work has taken back: the alarms its paths keep standing, its faults,
    /// its entry-node reports, a failed transfer and a failed store. It only
    /// reads, so [`Self::standing_now`] and the safety loop raise the same.
    fn raise_reported_work(&self, raw: &mut ActiveAlarms) {
        self.raise_transfer_fault(raw);
        self.raise_work_flags(raw);
        self.raise_work_faults(raw);
        for slot in 0..ENTRY_SLOTS {
            if self.entry_report_standing(slot).is_some() {
                raw.raise(entry_code(slot));
            }
        }
        self.raise_data_store(raw);
    }

    /// Reports `fault`: its alarm stands until a person resets after the report,
    /// since what it asks of people, such as lowering and inspecting a lift or
    /// finding a payload, is nothing the robot reads can tell has been done. A
    /// reset sent before the report and carried out after it leaves it standing.
    /// A fault whose code is Critical, as the steering check's is, also latches the
    /// robot's fault, which outlasts the reset; only a restart clears that.
    /// Wait-free.
    pub fn report_work_fault(&self, fault: WorkFault) {
        let report = self
            .work_reports
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            .saturating_add(1);
        self.work_faults[fault as usize].fetch_max(report, std::sync::atomic::Ordering::AcqRel);
    }

    /// Reports that step `stage` of a protocol run of `run` outlasted its time,
    /// numbered as a handshake failure numbers its step. Its alarm stands until the
    /// robot drops its PIO lines off the dock after it
    /// ([`settle_at_entry_node`](Self::settle_at_entry_node)) or a person resets
    /// after it. A step past the last code counts as the last: the robot refuses a
    /// longer run before it starts. Wait-free.
    pub fn report_stage_timeout(&self, run: PioRun, stage: usize) {
        let report = self
            .work_reports
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            .saturating_add(1);
        let slot = run_slot(run) * PIO_STAGES + stage.min(PIO_STAGES - 1);
        self.entry_reports[slot].fetch_max(report, std::sync::atomic::Ordering::AcqRel);
    }

    /// Reports that a pick at equipment that trades no signals found no payload at
    /// the port before the robot drove in or lifted. Its alarm stands until the
    /// robot stands at the entry node again
    /// ([`settle_at_entry_node`](Self::settle_at_entry_node)) or a person resets
    /// after it. Wait-free.
    pub fn report_payload_absent(&self) {
        let report = self
            .work_reports
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            .saturating_add(1);
        self.entry_reports[PAYLOAD_ABSENT_SLOT]
            .fetch_max(report, std::sync::atomic::Ordering::AcqRel);
    }

    /// Settles every entry-node alarm reported so far: the handshake ended off the
    /// dock with its PIO lines dropped, the state those alarms ask for. Each still
    /// stands for one safety cycle. Wait-free.
    pub fn settle_at_entry_node(&self) {
        let reported = self.work_reports.load(std::sync::atomic::Ordering::Acquire);
        self.stage_settled_through
            .fetch_max(reported, std::sync::atomic::Ordering::AcqRel);
    }

    /// Says how short of memory the host runs: the grade of its `HOST_MEMORY_*` alarm,
    /// or `None` when it does not run short. The alarm slows or pauses
    /// the robot by its grade as any other does. Wait-free.
    pub fn set_host_memory(&self, grade: Option<AlarmGrade>) {
        self.host_memory.store(
            encode_host_memory(grade),
            std::sync::atomic::Ordering::Release,
        );
    }

    /// Says whether the host's memory went unreported, its reader having heard nothing
    /// for a while after a reading: while it has, the safety loop raises
    /// `HOST_MEMORY_UNREPORTED`. Wait-free.
    pub fn set_host_memory_unreported(&self, unreported: bool) {
        self.host_unreported
            .store(unreported, std::sync::atomic::Ordering::Release);
    }

    /// Says whether the real-time threads keep running late: while they do, the safety
    /// loop raises `RT_TICKS_LATE`. Wait-free.
    pub fn set_rt_late(&self, late: bool) {
        self.rt_late
            .store(late, std::sync::atomic::Ordering::Release);
    }

    /// Says whether the robot has lost its fleet's broker: while it has, the safety
    /// loop raises `FLEET_LINK_LOST`. Wait-free.
    pub fn set_fleet_link_lost(&self, lost: bool) {
        self.fleet_link_lost
            .store(lost, std::sync::atomic::Ordering::Release);
    }

    /// Says whether `store` failed its last write: while any has, the safety loop raises
    /// `ROBOT_DATA_STORE_FAILED`. Wait-free.
    pub fn set_data_store_failed(&self, store: DataStore, failed: bool) {
        let bit = store as u8;
        if failed {
            self.data_store
                .fetch_or(bit, std::sync::atomic::Ordering::AcqRel);
        } else {
            self.data_store
                .fetch_and(!bit, std::sync::atomic::Ordering::AcqRel);
        }
    }

    /// Asks for the charge contactor closed (`true`) or open: the charge sequence's
    /// word. Asking again while it stands asks nothing new; asking after letting go is
    /// a new request, which a full stop that cut the last one does not hold. A request
    /// standing when a full stop lifts is cut with it, so the sequence asks anew once
    /// safety lets the robot run. Called by the sequence's owner alone. Wait-free.
    pub fn want_charge(&self, closed: bool) {
        use std::sync::atomic::Ordering;
        let request = self.charge_request.load(Ordering::Acquire);
        let held = request & 1 == 1;
        let next = match (held, closed) {
            (false, true) => request.saturating_add(3),
            (true, false) => request & !1,
            _ => return,
        };
        self.charge_request.store(next, Ordering::Release);
    }

    /// Whether the charge sequence holds the charge contactor, cut by a full stop or
    /// not: the robot stays still while it does.
    #[must_use]
    pub fn charge_held(&self) -> bool {
        self.charge_request
            .load(std::sync::atomic::Ordering::Acquire)
            & 1
            == 1
    }

    /// Holds the robot still at a charger (`true`) or lets it go: from the touch of
    /// the charger's contacts until it releases the robot, whatever the mode, since
    /// moving would tear the contacts apart. Called by the charge sequence's owner.
    /// Wait-free.
    pub fn hold_at_charger(&self, held: bool) {
        self.at_charger
            .store(held, std::sync::atomic::Ordering::Release);
    }

    /// Whether the robot is held still at a charger.
    #[must_use]
    pub fn held_at_charger(&self) -> bool {
        self.at_charger.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Whether the charge sequence asks for the charge contactor closed and no full
    /// stop has cut that request.
    #[must_use]
    pub fn charge_requested(&self) -> bool {
        let request = self
            .charge_request
            .load(std::sync::atomic::Ordering::Acquire);
        request & 1 == 1
            && self.charge_cut.load(std::sync::atomic::Ordering::Acquire) != (request >> 1) + 1
    }

    /// Whether the charge contactor is to close, for the bank's device thread: the
    /// sequence asks for it, the last cycle demanded no full stop, and no full stop
    /// cut the request. A cut request keeps the contactor open after a reset until
    /// the sequence lets go and asks again.
    pub(crate) fn charge_close_wanted(&self) -> bool {
        use std::sync::atomic::Ordering;
        let request = self.charge_request.load(Ordering::Acquire);
        if request & 1 == 0 {
            return false;
        }
        match self.stop_verdict.load(Ordering::Acquire) {
            NO_VERDICT | FULL_STOP => false,
            _ => self.charge_cut.load(Ordering::Acquire) != (request >> 1) + 1,
        }
    }

    /// Raises `EQUIPMENT_PAUSED` while the equipment pauses the handshake's step.
    fn raise_equipment_paused(&self, raw: &mut ActiveAlarms) {
        if self
            .equipment_paused
            .load(std::sync::atomic::Ordering::Acquire)
        {
            raw.raise(codes::EQUIPMENT_PAUSED);
        }
    }

    /// Raises the alarms the robot's work keeps standing for as long as it says.
    fn raise_work_flags(&self, raw: &mut ActiveAlarms) {
        self.raise_equipment_paused(raw);
        if self.charger_live.load(std::sync::atomic::Ordering::Acquire) {
            raw.raise(codes::CHARGER_OUTPUT_NOT_OFF);
        }
        if self
            .door_not_open
            .load(std::sync::atomic::Ordering::Acquire)
        {
            raw.raise(codes::DOOR_NOT_OPEN_ON_PASS);
        }
        self.raise_contactor_open_unconfirmed(raw);
        if self
            .steer_check_unconfirmed
            .load(std::sync::atomic::Ordering::Acquire)
        {
            raw.raise(codes::STEER_CHECK_UNCONFIRMED);
        }
    }

    /// Raises `CONTACTOR_OPEN_UNCONFIRMED` while the last check after a charge could
    /// not see the charge contactor open.
    fn raise_contactor_open_unconfirmed(&self, raw: &mut ActiveAlarms) {
        if self
            .contactor_open_unconfirmed
            .load(std::sync::atomic::Ordering::Acquire)
        {
            raw.raise(codes::CONTACTOR_OPEN_UNCONFIRMED);
        }
    }

    /// Raises the transfer fault while a payload moves and the PIO link is down, its
    /// module silent, or the handshake has reported a failure.
    fn raise_transfer_fault(&self, raw: &mut ActiveAlarms) {
        let transfer = self.transfer.load(std::sync::atomic::Ordering::Acquire);
        if !self.moves(transfer) {
            return;
        }
        let link_down = self.pio_link() != Some(PioLink::Connected)
            || raw.contains(codes::PIO_DEVICE_COMM_LOSS);
        if link_down || transfer != TRANSFER_MOVING {
            raw.raise(codes::PIO_TRANSFER_FAULT);
        }
    }

    /// Raises the alarm of each [`WorkFault`] whose latest report no reset covers.
    pub(crate) fn raise_work_faults(&self, raw: &mut ActiveAlarms) {
        let covered = self
            .work_cleared_through
            .load(std::sync::atomic::Ordering::Acquire);
        for fault in WorkFault::ALL {
            let reported =
                self.work_faults[fault as usize].load(std::sync::atomic::Ordering::Acquire);
            if reported > covered {
                raw.raise(fault.code());
            }
        }
    }

    /// Raises each entry-node alarm whose latest report neither a reset covers nor
    /// the robot has settled, and once any report it has not yet raised.
    fn raise_entry_reports(&self, raw: &mut ActiveAlarms) {
        for slot in 0..ENTRY_SLOTS {
            if let Some(reported) = self.entry_report_standing(slot) {
                raw.raise(entry_code(slot));
                self.entry_shown[slot].store(reported, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    /// The latest report of entry-node alarm `slot` while it stands: no reset
    /// covers it, and the robot has not settled it or the safety loop has not yet
    /// raised it. Reads only.
    fn entry_report_standing(&self, slot: usize) -> Option<u64> {
        let covered = self
            .work_cleared_through
            .load(std::sync::atomic::Ordering::Acquire);
        let settled = self
            .stage_settled_through
            .load(std::sync::atomic::Ordering::Acquire);
        let reported = self.entry_reports[slot].load(std::sync::atomic::Ordering::Acquire);
        let shown = self.entry_shown[slot].load(std::sync::atomic::Ordering::Relaxed);
        (reported > covered && (reported > settled || reported > shown)).then_some(reported)
    }

    /// Raises `ROBOT_DATA_STORE_FAILED` while one of the robot's stores has failed.
    fn raise_data_store(&self, raw: &mut ActiveAlarms) {
        if self.data_store.load(std::sync::atomic::Ordering::Acquire) != 0 {
            raw.raise(codes::ROBOT_DATA_STORE_FAILED);
        }
    }

    /// Raises `FLEET_LINK_LOST` while the robot has lost its fleet's broker.
    fn raise_fleet_link(&self, raw: &mut ActiveAlarms) {
        if self
            .fleet_link_lost
            .load(std::sync::atomic::Ordering::Acquire)
        {
            raw.raise(codes::FLEET_LINK_LOST);
        }
    }

    /// Raises what the host's health calls for: its memory's alarm
    /// ([`Self::raise_host_memory`]) and `RT_TICKS_LATE` ([`Self::raise_rt_late`]).
    fn raise_host_health(&self, raw: &mut ActiveAlarms) {
        self.raise_host_memory(raw);
        self.raise_rt_late(raw);
    }

    /// Raises `RT_TICKS_LATE` while the real-time threads keep running late.
    fn raise_rt_late(&self, raw: &mut ActiveAlarms) {
        if self.rt_late.load(std::sync::atomic::Ordering::Acquire) {
            raw.raise(codes::RT_TICKS_LATE);
        }
    }

    /// Raises the `HOST_MEMORY_*` alarm of the grade last set, and
    /// `HOST_MEMORY_UNREPORTED` beside it while the host goes unreported.
    fn raise_host_memory(&self, raw: &mut ActiveAlarms) {
        if self
            .host_unreported
            .load(std::sync::atomic::Ordering::Acquire)
        {
            raw.raise(codes::HOST_MEMORY_UNREPORTED);
        }
        let code =
            match decode_host_memory(self.host_memory.load(std::sync::atomic::Ordering::Acquire)) {
                Some(AlarmGrade::Caution) => codes::HOST_MEMORY_CAUTION,
                Some(AlarmGrade::Warning) => codes::HOST_MEMORY_WARNING,
                Some(_) => codes::HOST_MEMORY_DANGER,
                None => return,
            };
        raw.raise(code);
    }

    /// The field set the control loop last asked for.
    #[must_use]
    pub fn requested_field_set(&self) -> Option<u8> {
        u8::try_from(
            self.requested_field_set
                .load(std::sync::atomic::Ordering::Acquire),
        )
        .ok()
    }

    /// Read the latest published battery snapshot once.
    #[must_use]
    pub fn battery_status(&self) -> BatteryStatus {
        self.battery.peek()
    }

    /// Read the latest published contactor bank snapshot once.
    #[must_use]
    pub fn contactor_status(&self) -> ContactorBankStatus {
        self.contactor.peek()
    }

    /// Holds the battery's level as unknown until
    /// [`battery_reported`](Self::battery_reported): for a battery that is a device.
    pub(crate) fn await_battery(&self) {
        self.battery_awaited
            .store(true, std::sync::atomic::Ordering::Release);
    }

    /// The battery device published its first frame. Called after the frame is
    /// published: whoever sees the level known sees the frame.
    pub(crate) fn battery_reported(&self) {
        self.battery_awaited
            .store(false, std::sync::atomic::Ordering::Release);
    }

    /// Records whether the device whose silence raises `code` is silent, for the values
    /// that are not known without it: the operating switch's mode and the battery's level.
    fn note_silence(&self, code: AlarmCode, silent: bool) {
        let flag = match code {
            codes::OPERATING_SWITCH_COMM_LOSS => &self.switch_silent,
            codes::BMS_COMMUNICATION_LOST => &self.battery_silent,
            _ => return,
        };
        flag.store(silent, std::sync::atomic::Ordering::Release);
    }

    /// The battery's state of charge, `None` while a battery device has yet to give
    /// its first frame or is silent. Wait-free.
    #[must_use]
    pub fn known_battery(&self) -> Option<f32> {
        let unknown = [&self.battery_awaited, &self.battery_silent]
            .into_iter()
            .any(|flag| flag.load(std::sync::atomic::Ordering::Acquire));
        (!unknown).then(|| self.battery_status().preferred_soc)
    }

    /// Scalar reader — returns the `preferred_soc` field of the
    /// current battery snapshot promoted back to `f64`.
    #[must_use]
    pub fn battery(&self) -> f64 {
        f64::from(self.battery_status().preferred_soc)
    }

    /// Raises the E-Stop. Wait-free; any thread, any time.
    pub fn request_estop(&self) {
        self.estop_requests
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }

    /// Requests made so far: what a clear captures when it is sent.
    #[must_use]
    pub fn estop_requests(&self) -> u64 {
        self.estop_requests
            .load(std::sync::atomic::Ordering::Acquire)
    }

    /// What a reset sent now covers.
    #[must_use]
    pub fn frontier(&self) -> ResetFrontier {
        ResetFrontier {
            stops: self.estop_requests(),
            work: self.work_reports.load(std::sync::atomic::Ordering::Acquire),
        }
    }

    /// Clears every request made and every work fault reported so far, and counts
    /// the clear.
    pub fn clear_estop(&self) {
        self.clear_estop_through(self.frontier());
    }

    /// A person's reset: clears the requests and work faults up to `through` and counts
    /// the clear; a request made or a fault reported after `through` was captured still
    /// stands.
    ///
    /// The flags go down before the counts go up, so a reader that loads the
    /// counts first and sees this clear also sees them down.
    pub fn clear_estop_through(&self, through: ResetFrontier) {
        self.work_cleared_through
            .fetch_max(through.work, std::sync::atomic::Ordering::AcqRel);
        self.estop_cleared_through
            .fetch_max(through.stops, std::sync::atomic::Ordering::AcqRel);
        self.resets
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        self.estop_clears
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    /// Clears the requests up to `through` as nobody at the robot does, and counts the
    /// clear. It is no reset: work faults stand, and so does a stop that has any other
    /// cause, though the cause is gone.
    pub fn release_estop_through(&self, through: ResetFrontier) {
        self.estop_cleared_through
            .fetch_max(through.stops, std::sync::atomic::Ordering::AcqRel);
        self.estop_clears
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    /// How many times a person has reset the robot.
    fn resets(&self) -> u64 {
        self.resets.load(std::sync::atomic::Ordering::Acquire)
    }

    /// How many times the E-Stop request has been cleared.
    #[must_use]
    pub fn estop_clears(&self) -> u64 {
        self.estop_clears.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Cleared-through first, then requests: a request or clear racing the
    /// two loads can only make the answer `true`, never lose a stop.
    #[must_use]
    pub fn is_estop_requested(&self) -> bool {
        let cleared = self
            .estop_cleared_through
            .load(std::sync::atomic::Ordering::Acquire);
        self.estop_requests() > cleared
    }
}

/// The full stops people have to reset: every cause but software's own request, from the
/// cycle that sees it until one that has sampled a reset made after. The cause may be
/// gone long before.
#[derive(Debug, Default)]
struct UnresetStops {
    causes: ActiveAlarms,
    /// The resets the last cycle sampled.
    resets: u64,
}

impl UnresetStops {
    /// Takes in a cycle that raised `alarms`, having sampled `resets` before it read any
    /// of them, and returns the causes that stand.
    fn cycle(&mut self, resets: u64, alarms: &ActiveAlarms, table: &AlarmTable) -> ActiveAlarms {
        if resets != self.resets {
            *self = Self {
                causes: ActiveAlarms::NONE,
                resets,
            };
        }
        let mut now = table.full_stops(alarms);
        now.set(codes::ESTOP_REQUESTED, false);
        self.causes.union(&now);
        self.causes
    }
}

/// The safety loop's memory of the protective-stop device's self test.
///
/// A report of failure fails start-up for good, from any device. On a device that
/// tests itself, start-up also waits for its result, from its first answer for the
/// time it was given; past that time it fails for good with
/// `SAFETY_SELF_TEST_NO_RESULT`, and a later pass does not clear it. Before the
/// device's first answer nothing is timed: the first answers have their own time.
/// See ADR-090.
#[derive(Debug, Default)]
struct SelfTestCheck {
    /// Never cleared: a device that found itself unfit is not trusted on a later pass.
    failed: bool,
    passed: bool,
    /// When the device first answered, in ms.
    since: Option<u64>,
    /// Never cleared, as `failed`.
    overdue: bool,
}

impl SelfTestCheck {
    /// The start-up verdict once the self test is judged too, raising what it leaves
    /// standing into `raw`.
    fn judge(
        &mut self,
        before: BootVerdict,
        inputs: &SafetyInputs,
        fields: ProtectiveFieldStatus,
        now_ms: u64,
        raw: &mut ActiveAlarms,
    ) -> BootVerdict {
        self.failed |= fields.self_test == SelfTest::Failed;
        if self.failed {
            raw.raise(codes::SAFETY_SELF_TEST_FAILED);
            return BootVerdict::Failed;
        }
        let Some(test) = inputs.self_test.get() else {
            return before;
        };
        if !self.passed && !self.overdue {
            self.passed = fields.self_test == SelfTest::Passed;
            if self.since.is_none() && test.answered.seen() {
                self.since = Some(now_ms);
            }
            self.overdue = !self.passed
                && self
                    .since
                    .is_some_and(|at| now_ms.saturating_sub(at) > test.limit_ms);
            if self.overdue {
                // Permitted: once per start, for the person who looks.
                permit_alloc(|| {
                    tracing::error!(
                        "SafetyThread: the protective-stop device reported no self-test result within {} ms of its first answer",
                        test.limit_ms
                    );
                });
            }
        }
        if self.overdue {
            raw.raise(codes::SAFETY_SELF_TEST_NO_RESULT);
            BootVerdict::Failed
        } else if self.passed || before != BootVerdict::Passed {
            before
        } else {
            BootVerdict::Pending
        }
    }

    /// Whether the steps after the self test may start acting, as of the last
    /// [`judge`](Self::judge): the device has passed it, or does not test itself;
    /// never after a failure, nor past its time, when it can no longer pass.
    fn lets_later_steps_start(&self, inputs: &SafetyInputs) -> bool {
        !self.failed && (self.passed || inputs.self_test.get().is_none())
    }

    /// The test as a step of start-up at `now_ms`; `None` on a device that does not
    /// test itself. It waits for the device's first answer, then runs against the
    /// device's time.
    fn step(&self, inputs: &SafetyInputs, now_ms: u64) -> Option<CheckStep> {
        let test = inputs.self_test.get()?;
        let item = CheckItem::SafetySelfTest;
        Some(if self.failed {
            CheckStep::new(item, StepState::Failed).raised(codes::SAFETY_SELF_TEST_FAILED)
        } else if self.overdue {
            CheckStep::new(item, StepState::Failed).raised(codes::SAFETY_SELF_TEST_NO_RESULT)
        } else if self.passed {
            CheckStep::new(item, StepState::Passed)
        } else if let Some(at) = self.since {
            CheckStep::new(item, StepState::Running).timed(now_ms.saturating_sub(at), test.limit_ms)
        } else {
            CheckStep::new(item, StepState::Waiting)
        })
    }
}

/// How long the main contactor has to open once the start-up check asks for its
/// cut, in ms: a contactor drops out in tens of ms and the PLC answers within its
/// cycle.
const MAIN_OPEN_TEST_MS: u64 = 2_000;

/// The safety loop's memory of the main contactor's start-up check, for a model that
/// asks for it: start-up waits until the contactor has been seen open since the robot
/// started.
///
/// One found open needs nothing more: after a cold start the contactor is open until
/// a person's reset, and a welded one reads conducting with its coil off. One found
/// conducting, as after a restart of the software alone, is asked open and the
/// request withdrawn once it opens; the PLC, or a person's reset on a model that
/// recloses by hand, closes it again. A person is never made to reset twice. One that
/// stays conducting past [`MAIN_OPEN_TEST_MS`] is welded: start-up fails, until
/// restarted, with `CONTACTOR_WELD_DETECTED`. A bank that falls silent meanwhile is
/// not taken for welded: its own code stands and the time starts again.
///
/// The cut is asked for only once the protective-stop device has checked itself
/// ([`SelfTestCheck`]). Finding the contactor open asks nothing and is noted at
/// once. Waiting for the other devices' first answers would not do: one powered
/// through the main contactor may answer only once it has been cut and closed again.
/// See ADR-090.
///
/// Once start-up has seen it open, the check goes on watching every cut a full stop
/// asks for: a contactor still conducting [`MAIN_OPEN_TEST_MS`] after the cut was
/// asked is welded, by the same evidence as at start-up, and raises
/// `CONTACTOR_WELD_DETECTED` until restarted. A bank that falls silent meanwhile
/// starts the time again here too. Only a model whose PLC takes the cut request
/// runs it: on any other, a contactor that stays closed through a full stop is
/// doing what its PLC was told. See ADR-079.
#[derive(Debug, Default)]
struct MainOpenCheck {
    step: MainOpenStep,
    /// Since when a full stop's cut has been asked with the contactor conducting,
    /// once start-up has seen it open.
    cut_since: Option<u64>,
    /// A cut found the contactor welded after start-up. Never cleared: only a new
    /// process checks it again.
    welded_since_start: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum MainOpenStep {
    /// No report of the main contactor yet.
    #[default]
    Waiting,
    /// Found conducting; the cut asked for since `since`.
    Asking {
        since: u64,
    },
    Seen,
    Welded,
}

impl MainOpenCheck {
    /// The start-up verdict once the main contactor is judged too. `main` is what the
    /// bank last reported of it; `may_cut`, whether the cut may be asked for yet.
    fn judge(
        &mut self,
        before: BootVerdict,
        inputs: &SafetyInputs,
        (main, may_cut): (Option<ContactorState>, bool),
        now_ms: u64,
        raw: &mut ActiveAlarms,
    ) -> BootVerdict {
        if !inputs
            .main_open_tested
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return before;
        }
        // Open only as reported parted: one still dropping out or in a fault is
        // neither seen open nor taken for welded.
        let open = matches!(
            main,
            Some(ContactorState::Open | ContactorState::PreCharging)
        );
        let conducting = main.is_some_and(ContactorState::is_conducting);
        self.step = match self.step {
            MainOpenStep::Waiting | MainOpenStep::Asking { .. } if open => {
                inputs.ask_boot_cut(false);
                MainOpenStep::Seen
            }
            MainOpenStep::Waiting if conducting && may_cut => {
                inputs.ask_boot_cut(true);
                MainOpenStep::Asking { since: now_ms }
            }
            MainOpenStep::Asking { .. } if raw.contains(codes::CONTACTOR_CONTROLLER_COMM_LOSS) => {
                MainOpenStep::Asking { since: now_ms }
            }
            MainOpenStep::Asking { since }
                if conducting && now_ms.saturating_sub(since) > MAIN_OPEN_TEST_MS =>
            {
                inputs.ask_boot_cut(false);
                MainOpenStep::Welded
            }
            step => step,
        };
        if self.step == MainOpenStep::Seen {
            self.watch_cuts(inputs, conducting, now_ms, raw);
        }
        match self.step {
            MainOpenStep::Seen => before,
            MainOpenStep::Welded => {
                raw.raise(codes::CONTACTOR_WELD_DETECTED);
                BootVerdict::Failed
            }
            MainOpenStep::Waiting | MainOpenStep::Asking { .. } => match before {
                BootVerdict::Passed => BootVerdict::Pending,
                verdict => verdict,
            },
        }
    }

    /// Times a full stop's cut against a contactor still `conducting` at `now_ms`,
    /// and raises the weld it finds, or found before, into `raw`.
    fn watch_cuts(
        &mut self,
        inputs: &SafetyInputs,
        conducting: bool,
        now_ms: u64,
        raw: &mut ActiveAlarms,
    ) {
        let cut_asked = inputs.main_cut_wanted() == Some(true);
        self.cut_since = if !(cut_asked && conducting) {
            None
        } else if raw.contains(codes::CONTACTOR_CONTROLLER_COMM_LOSS) {
            Some(now_ms)
        } else {
            Some(self.cut_since.unwrap_or(now_ms))
        };
        if self
            .cut_since
            .is_some_and(|since| now_ms.saturating_sub(since) > MAIN_OPEN_TEST_MS)
        {
            if !self.welded_since_start {
                // Permitted: once, for the person who looks.
                permit_alloc(|| {
                    tracing::error!(
                        "SafetyThread: the main contactor still conducts {MAIN_OPEN_TEST_MS} ms \
                         after a full stop asked for its cut: welded"
                    );
                });
            }
            self.welded_since_start = true;
        }
        if self.welded_since_start {
            raw.raise(codes::CONTACTOR_WELD_DETECTED);
        }
    }

    /// The check as a step of start-up at `now_ms`; `None` on a model that does not
    /// ask for it. Before the bank's first report of the contactor it waits, and while
    /// the cut is asked for it runs against [`MAIN_OPEN_TEST_MS`].
    fn step(&self, inputs: &SafetyInputs, now_ms: u64) -> Option<CheckStep> {
        if !inputs
            .main_open_tested
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return None;
        }
        let item = CheckItem::MainContactorOpen;
        Some(match self.step {
            MainOpenStep::Waiting => CheckStep::new(item, StepState::Waiting),
            MainOpenStep::Asking { since } => CheckStep::new(item, StepState::Running)
                .timed(now_ms.saturating_sub(since), MAIN_OPEN_TEST_MS),
            MainOpenStep::Seen => CheckStep::new(item, StepState::Passed),
            MainOpenStep::Welded => {
                CheckStep::new(item, StepState::Failed).raised(codes::CONTACTOR_WELD_DETECTED)
            }
        })
    }
}

/// The safety loop's memory of the brake's start-up check, for a model that asks
/// for it: start-up waits until the release switches have reported every brake
/// held, and fails for good, until restarted, on an engage timeout reported first.
/// The timeout's own alarm, `BRAKE_ENGAGE_TIMEOUT`, is the brake fault's. See
/// ADR-090.
#[derive(Debug, Default)]
struct BrakeHoldCheck {
    held: bool,
    failed: bool,
}

impl BrakeHoldCheck {
    /// The start-up verdict once the brake's hold is judged too.
    fn judge(&mut self, devices: BootVerdict, inputs: &SafetyInputs) -> BootVerdict {
        if !inputs
            .brake_hold_checked
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return devices;
        }
        if !self.held && !self.failed {
            self.held = inputs.brake_held.load(std::sync::atomic::Ordering::Acquire);
            self.failed = !self.held && inputs.brake_fault() == BrakeFault::EngageTimeout;
        }
        match devices {
            _ if self.failed => BootVerdict::Failed,
            BootVerdict::Passed if !self.held => BootVerdict::Pending,
            verdict => verdict,
        }
    }

    /// The check as a step of start-up; `None` on a model that does not ask for it.
    /// It runs against no time of its own: the brake's engage timeout is the device's.
    fn step(&self, inputs: &SafetyInputs) -> Option<CheckStep> {
        if !inputs
            .brake_hold_checked
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return None;
        }
        let item = CheckItem::BrakeHold;
        Some(if self.failed {
            CheckStep::new(item, StepState::Failed).raised(codes::BRAKE_ENGAGE_TIMEOUT)
        } else if self.held {
            CheckStep::new(item, StepState::Passed)
        } else {
            CheckStep::new(item, StepState::Running)
        })
    }
}

/// What the start-up brake release test runs on. See
/// [`RobotProcess::test_brake_release_at_start`](crate::RobotProcess::test_brake_release_at_start).
#[derive(Debug, Clone)]
pub(crate) struct ReleaseTestPlan {
    /// How far from level the robot may stand, in rad.
    pub level_limit_rad: f64,
    /// The load sensors that tell the robot carries nothing, one for each slot it
    /// carries a payload in; none where a slot has no sensor, and the test cannot tell.
    pub load: Vec<crate::attachment_runtime::SharedSnapshot>,
    /// The robot may stand docked as this start finds it.
    pub docked: bool,
}

/// How long each move of the brake release test may take, in ms: the release, and
/// the engage after it.
const RELEASE_TEST_STEP_MS: u64 = 5_000;
/// How long the brake release test waits, once the checks that move nothing have
/// passed, for what it is judged on to be read and met: the IMU's first reading and
/// the safety fields' set confirmed come within a few device cycles, a person
/// passing through the fields or a stop raised at start-up go again. Past it the
/// test does not run.
const RELEASE_TEST_READ_MS: u64 = 5_000;

/// Where the start-up brake release test stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleaseStep {
    /// For the checks that move nothing to pass, and then, since `read_since`, for
    /// the conditions to be read.
    Waiting {
        read_since: Option<u64>,
    },
    /// The brakes asked released, since then.
    Releasing {
        since: u64,
    },
    /// The brakes asked held again, since then; `released` says they were seen
    /// released first.
    Engaging {
        since: u64,
        released: bool,
    },
    Done(ReleaseOutcome),
}

/// How the start-up brake release test ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleaseOutcome {
    /// Released and engaged again, by the release switches.
    Passed,
    /// Not run or not seen released: `BRAKE_REENGAGE_UNCONFIRMED` stands until the
    /// robot is seen to release its brakes and engage them again.
    Unconfirmed { released_since: bool },
    /// Told to engage again and did not: start-up fails until restarted.
    Failed,
}

/// The start-up brake release test, once the checks that move nothing have passed:
/// with the robot not where it may stand docked, nothing in its safety fields and
/// their set confirmed, no payload by its load sensor, level within the model's
/// limit by its IMU and no stop demanded, the brakes are released and, once their
/// switches say so, engaged again. A condition not yet read or met is waited for up
/// to [`RELEASE_TEST_READ_MS`]; one that lasts, the robot docked or no load sensor,
/// ends the test before it moves at once. A
/// move that does not end in [`RELEASE_TEST_STEP_MS`] or a condition that breaks on
/// the way ends the release at once. Start-up waits for it; an engage that does not come fails start-up with
/// `BRAKE_ENGAGE_TIMEOUT` until restarted. A test that cannot run, or did not see
/// the release, leaves `BRAKE_REENGAGE_UNCONFIRMED` standing until a later release
/// and engage are seen. See ADR-090 and ADR-079.
#[derive(Debug)]
struct ReleaseTest {
    step: ReleaseStep,
}

impl Default for ReleaseTest {
    fn default() -> Self {
        Self {
            step: ReleaseStep::Waiting { read_since: None },
        }
    }
}

impl ReleaseTest {
    /// The start-up verdict once the release test is judged too, raising what the
    /// test leaves standing into `raw`. An IMU whose silence this cycle already
    /// raised into `raw` reads no tilt: its last reading stays stored until its
    /// thread gives up on the device, and it is not the robot's stand now.
    fn judge(
        &mut self,
        before: BootVerdict,
        inputs: &SafetyInputs,
        fields: ProtectiveFieldStatus,
        now_ms: u64,
        raw: &mut ActiveAlarms,
    ) -> BootVerdict {
        let Some(plan) = inputs.release_test.get() else {
            return before;
        };
        let imu_current = !raw.contains(codes::IMU_COMM_LOSS);
        let readiness = if before == BootVerdict::Passed {
            readiness(plan, inputs, fields, imu_current)
        } else {
            Readiness::No("the checks that move nothing have not passed")
        };
        match (self.step, readiness) {
            (ReleaseStep::Waiting { .. }, _) if before != BootVerdict::Passed => return before,
            (ReleaseStep::Waiting { .. }, Readiness::Go) => {
                inputs.ask_brake_test_release(true);
                self.step = ReleaseStep::Releasing { since: now_ms };
                return BootVerdict::Pending;
            }
            (ReleaseStep::Waiting { read_since }, Readiness::NotYet(_))
                if now_ms.saturating_sub(read_since.unwrap_or(now_ms)) <= RELEASE_TEST_READ_MS =>
            {
                self.step = ReleaseStep::Waiting {
                    read_since: read_since.or(Some(now_ms)),
                };
                return BootVerdict::Pending;
            }
            (ReleaseStep::Waiting { .. }, Readiness::No(why) | Readiness::NotYet(why)) => {
                log_release_test("not run", why);
                self.step = ReleaseStep::Done(ReleaseOutcome::Unconfirmed {
                    released_since: false,
                });
            }
            (ReleaseStep::Releasing { since }, readiness) => {
                let released = inputs.brake_report() == Some(true);
                let late = now_ms.saturating_sub(since) > RELEASE_TEST_STEP_MS;
                let cut = match readiness {
                    _ if released => None,
                    Readiness::No(why) | Readiness::NotYet(why) => Some(why),
                    Readiness::Go if late => Some("the brakes were not seen released in time"),
                    Readiness::Go => None,
                };
                if let Some(why) = cut {
                    log_release_test("cut short", why);
                }
                if released || cut.is_some() {
                    inputs.ask_brake_test_release(false);
                    self.step = ReleaseStep::Engaging {
                        since: now_ms,
                        released,
                    };
                }
                return BootVerdict::Pending;
            }
            (ReleaseStep::Engaging { since, released }, _) => {
                if inputs.brake_held() {
                    if released {
                        log_release_test("passed", "the brakes released and engaged again");
                    }
                    self.step = ReleaseStep::Done(if released {
                        ReleaseOutcome::Passed
                    } else {
                        ReleaseOutcome::Unconfirmed {
                            released_since: false,
                        }
                    });
                } else if inputs.brake_fault() == BrakeFault::EngageTimeout
                    || now_ms.saturating_sub(since) > RELEASE_TEST_STEP_MS
                {
                    log_release_test("failed", "the brakes did not engage again");
                    self.step = ReleaseStep::Done(ReleaseOutcome::Failed);
                } else {
                    return BootVerdict::Pending;
                }
            }
            (ReleaseStep::Done(_), _) => {}
        }
        match &mut self.step {
            ReleaseStep::Done(ReleaseOutcome::Failed) => {
                raw.raise(codes::BRAKE_ENGAGE_TIMEOUT);
                BootVerdict::Failed
            }
            ReleaseStep::Done(ReleaseOutcome::Unconfirmed { released_since }) => {
                *released_since |= inputs.brake_report() == Some(true);
                if *released_since && inputs.brake_held() {
                    self.step = ReleaseStep::Done(ReleaseOutcome::Passed);
                } else {
                    raw.raise(codes::BRAKE_REENGAGE_UNCONFIRMED);
                }
                before
            }
            _ => before,
        }
    }

    /// The test as a step of start-up at `now_ms`; `None` on a model that does not run
    /// it. It waits for the checks that move nothing, runs against
    /// [`RELEASE_TEST_READ_MS`] while it waits for its conditions and against
    /// [`RELEASE_TEST_STEP_MS`] for each move. Unconfirmed turns passed once a later
    /// release and engage are seen, as its alarm clears then.
    fn step(&self, inputs: &SafetyInputs, now_ms: u64) -> Option<CheckStep> {
        inputs.release_test.get()?;
        let item = CheckItem::BrakeReleaseTest;
        let running = |since: u64, limit| {
            CheckStep::new(item, StepState::Running).timed(now_ms.saturating_sub(since), limit)
        };
        Some(match self.step {
            ReleaseStep::Waiting { read_since: None } => CheckStep::new(item, StepState::Waiting),
            ReleaseStep::Waiting {
                read_since: Some(since),
            } => running(since, RELEASE_TEST_READ_MS),
            ReleaseStep::Releasing { since } | ReleaseStep::Engaging { since, .. } => {
                running(since, RELEASE_TEST_STEP_MS)
            }
            ReleaseStep::Done(ReleaseOutcome::Passed) => CheckStep::new(item, StepState::Passed),
            ReleaseStep::Done(ReleaseOutcome::Unconfirmed { .. }) => {
                CheckStep::new(item, StepState::Unconfirmed)
                    .raised(codes::BRAKE_REENGAGE_UNCONFIRMED)
            }
            ReleaseStep::Done(ReleaseOutcome::Failed) => {
                CheckStep::new(item, StepState::Failed).raised(codes::BRAKE_ENGAGE_TIMEOUT)
            }
        })
    }
}

/// Logs, once, how the brake release test ended and why, for the person who looks.
fn log_release_test(ended: &str, why: &str) {
    // Permitted: once per start.
    permit_alloc(|| {
        if ended == "failed" {
            tracing::error!("SafetyThread: brake release test {ended}: {why}");
        } else {
            tracing::info!("SafetyThread: brake release test {ended}: {why}");
        }
    });
}

/// Whether the brakes may be released for the brake release test now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Readiness {
    Go,
    /// A condition is not read or not met yet, the one named: it may come.
    NotYet(&'static str),
    /// A condition that lasts is not met, the one named: the robot may stand
    /// docked, or no load sensor can tell it carries nothing.
    No(&'static str),
}

/// Whether the brakes may be released for the brake release test now. Without
/// `imu_current` the IMU's tilt is not read.
fn readiness(
    plan: &ReleaseTestPlan,
    inputs: &SafetyInputs,
    fields: ProtectiveFieldStatus,
    imu_current: bool,
) -> Readiness {
    let tilt = inputs.imu_tilt().filter(|_| imu_current);
    let intruded =
        fields.estop || fields.hw_protective || fields.sw_protective || fields.warnings != 0;
    // Each sensor is read once: one that reads a payload for the first time in between would
    // pass for reading none.
    let (mut laden, mut unread) = (false, false);
    for load in &plan.load {
        match probe_robot::Load::sensed(true, load.get().loaded) {
            probe_robot::Load::Present => laden = true,
            probe_robot::Load::Unknown => unread = true,
            probe_robot::Load::Absent => {}
        }
    }
    if plan.docked {
        Readiness::No("the robot may stand docked")
    } else if plan.load.is_empty() {
        Readiness::No("no load sensor tells the robot carries nothing")
    } else if laden {
        Readiness::NotYet("the robot carries a payload")
    } else if unread {
        Readiness::NotYet("the load sensor cannot tell whether the robot carries a payload")
    } else if !inputs.run_permitted() {
        Readiness::NotYet("a stop is demanded")
    } else if intruded {
        Readiness::NotYet("something is in the safety fields")
    } else if tilt.is_some_and(|tilt| tilt > plan.level_limit_rad) {
        Readiness::NotYet("the robot stands off level")
    } else if tilt.is_none() {
        Readiness::NotYet("the IMU has not read the robot level")
    } else if fields.active_set.is_none() {
        Readiness::NotYet("the safety fields' set is not confirmed")
    } else {
        Readiness::Go
    }
}

/// The safety loop's memory of each watched device: the last heartbeat it saw and
/// when, when its first-answer time started, and whether it ran past it.
struct DeviceWatch {
    seen: [(u64, u64); MAX_WATCHED_DEVICES],
    power_up: [Option<u64>; MAX_WATCHED_DEVICES],
    /// Never cleared: only a new process checks the device again. Raising it again
    /// every cycle keeps the fault standing through a reset.
    no_answer: [bool; MAX_WATCHED_DEVICES],
    self_test: SelfTestCheck,
    main_open: MainOpenCheck,
    brake_hold: BrakeHoldCheck,
    release_test: ReleaseTest,
    /// The first answers as a step of start-up, as the last check found them; `None`
    /// while nothing is watched.
    answers: Option<CheckStep>,
}

impl DeviceWatch {
    fn new() -> Self {
        Self {
            seen: [(u64::MAX, 0); MAX_WATCHED_DEVICES],
            power_up: [None; MAX_WATCHED_DEVICES],
            no_answer: [false; MAX_WATCHED_DEVICES],
            self_test: SelfTestCheck::default(),
            main_open: MainOpenCheck::default(),
            brake_hold: BrakeHoldCheck::default(),
            release_test: ReleaseTest::default(),
            answers: None,
        }
    }

    /// Raises the code of every watched device whose heartbeat has not moved for its
    /// stale time since it first answered, its [`WatchedDevice::no_answer_code`] for
    /// one that never answered in its first-answer time; an operating switch silent so
    /// leaves the mode unknown ([`SafetyInputs::operating_mode`]), and a battery its
    /// level ([`SafetyInputs::known_battery`]); returns the start-up verdict
    /// on them, on the protective-stop device's self test ([`SelfTestCheck`]), on the
    /// main contactor ([`MainOpenCheck`]), on the brake's hold ([`BrakeHoldCheck`]) and on the brake
    /// release test ([`ReleaseTest`]), with how many devices it looked at. `main` is
    /// what the contactor bank last reported of the main contactor.
    ///
    /// A flag a device reports at start-up fails nothing here: it raises its own code
    /// at its own grade, as it does at any other time.
    fn check(
        &mut self,
        inputs: &SafetyInputs,
        now_ms: u64,
        (main, fields): (Option<ContactorState>, ProtectiveFieldStatus),
        raw: &mut ActiveAlarms,
    ) -> (BootVerdict, usize) {
        let main_closed = main.is_some_and(ContactorState::is_conducting);
        // Assembled first: a contactor is fitted before the assembly closes, so once
        // it reads closed, a contactor not fitted is one the robot does not have.
        // Before that it may only not be attached yet.
        let no_contactor = inputs.is_assembled()
            && !inputs
                .contactor_fitted
                .load(std::sync::atomic::Ordering::Acquire);
        let mut verdict = BootVerdict::Passed;
        let mut covered = 0;
        let mut unanswered = DeviceSet::NONE;
        let mut missing = DeviceSet::NONE;
        let mut missing_code = None;
        // Of the devices waited for with their power up, the one nearest its time:
        // how long it has waited and its time.
        let mut nearest: Option<(u64, u64)> = None;
        for (i, slot) in inputs.watched.iter().enumerate() {
            let Some(device) = slot.get() else { continue };
            covered += 1;
            let count = device.heartbeat.count();
            let answered = count > 0 && device.first_report.as_ref().is_none_or(FirstReport::seen);
            if answered {
                if count != self.seen[i].0 {
                    self.seen[i] = (count, now_ms);
                }
                let silent = now_ms.saturating_sub(self.seen[i].1) > u64::from(device.stale_ms);
                if silent {
                    raw.raise(device.code);
                }
                inputs.note_silence(device.code, silent);
            } else {
                let powered = match device.rail {
                    PowerRail::Control => true,
                    PowerRail::MainContactor => main_closed || no_contactor,
                };
                // Timed from the latest closing: a device whose power was cut before
                // it answered, by the start-up check of the main contactor among others,
                // waits for its power again.
                if !powered {
                    self.power_up[i] = None;
                } else if self.power_up[i].is_none() {
                    self.power_up[i] = Some(now_ms);
                }
                let overdue = self.power_up[i]
                    .is_some_and(|up| now_ms.saturating_sub(up) > device.first_answer_ms);
                unanswered = unanswered.with(i);
                if let Some(up) = self.power_up[i] {
                    let waited = now_ms.saturating_sub(up);
                    let left = |(waited, limit): (u64, u64)| limit.saturating_sub(waited);
                    let this = (waited, device.first_answer_ms);
                    if nearest.is_none_or(|other| left(this) < left(other)) {
                        nearest = Some(this);
                    }
                }
                if overdue && !self.no_answer[i] {
                    // Permitted: once per device, for the person who looks.
                    permit_alloc(|| {
                        tracing::error!(
                            "SafetyThread: device '{}' did not answer within {} ms of its power",
                            device.name,
                            device.first_answer_ms
                        );
                    });
                }
                self.no_answer[i] |= overdue;
                if verdict == BootVerdict::Passed {
                    verdict = BootVerdict::Pending;
                }
            }
            if self.no_answer[i] {
                raw.raise(device.no_answer_code());
                // One step, one code: of two kinds missing, the general one.
                missing_code = Some(match missing_code {
                    Some(code) if code != device.no_answer_code() => {
                        codes::DEVICE_NO_ANSWER_AT_BOOT
                    }
                    _ => device.no_answer_code(),
                });
                verdict = BootVerdict::Failed;
                missing = missing.with(i);
            }
        }
        let item = CheckItem::DevicesAnswer;
        self.answers = (covered > 0).then(|| {
            if let Some(code) = missing_code {
                CheckStep::new(item, StepState::Failed)
                    .raised(code)
                    .waiting_for(missing)
            } else if unanswered.is_empty() {
                CheckStep::new(item, StepState::Passed)
            } else {
                let step = CheckStep::new(item, StepState::Running).waiting_for(unanswered);
                nearest.map_or(step, |(waited, limit)| step.timed(waited, limit))
            }
        });
        let verdict = self.self_test.judge(verdict, inputs, fields, now_ms, raw);
        let may_cut = self.self_test.lets_later_steps_start(inputs);
        let opened = self
            .main_open
            .judge(verdict, inputs, (main, may_cut), now_ms, raw);
        let held = self.brake_hold.judge(opened, inputs);
        (
            self.release_test.judge(held, inputs, fields, now_ms, raw),
            covered,
        )
    }

    /// The start-up check's steps as the last [`check`](Self::check) at `now_ms` left
    /// them, in the order they run, with those the model does not run left out. The
    /// check stays running here: the control loop adds the first pose and says when
    /// start-up is over.
    fn self_check(&self, inputs: &SafetyInputs, now_ms: u64) -> SelfCheck {
        let mut check = SelfCheck::new(CheckOccasion::Boot);
        let steps = [
            self.answers,
            self.self_test.step(inputs, now_ms),
            self.main_open.step(inputs, now_ms),
            self.brake_hold.step(inputs),
            self.release_test.step(inputs, now_ms),
        ];
        for step in steps.into_iter().flatten() {
            check.push(step);
        }
        check
    }
}

impl SafetyFeeds {
    /// Publish a new battery snapshot, typically converted from a fresh `BMS`
    /// telemetry frame via [`BatteryStatus::from_frame`]. Does nothing once
    /// the battery end was taken.
    pub fn set_battery_status(&mut self, status: BatteryStatus) {
        if let Some(battery) = &mut self.battery {
            battery.publish(status);
        }
    }

    /// Publish a new contactor bank snapshot, typically converted via
    /// `ContactorBankStatus::from(&contactor_telemetry)`. Does nothing once the
    /// contactor end was taken.
    pub fn set_contactor_status(&mut self, status: ContactorBankStatus) {
        if let Some(contactor) = &mut self.contactor {
            contactor.publish(status);
        }
    }

    /// Takes the battery end out for a BMS device; `None` if already taken.
    pub fn take_battery(&mut self) -> Option<BatteryFeed> {
        self.battery.take().map(BatteryFeed)
    }

    /// Takes out the writer of what the loops judge the robot by; `None` once taken.
    pub fn take_judge(&mut self) -> Option<Judge> {
        self.judge.take()
    }

    /// Takes the contactor end out for a contactor device; `None` if already taken.
    pub fn take_contactor(&mut self) -> Option<ContactorFeed> {
        self.contactor.take().map(ContactorFeed)
    }

    /// Takes the field end out for a protective-stop device; `None` if already taken.
    pub fn take_fields(&mut self) -> Option<FieldFeed> {
        self.fields.take().map(FieldFeed)
    }

    /// Scalar setter — publishes a [`BatteryStatus::UNKNOWN`]-derived frame
    /// with the given `SoC`.
    ///
    /// Kept for simulation runtimes that drive `SoC` directly rather
    /// than via a full `BMS` telemetry conversion. `NaN` / infinite
    /// inputs propagate so [`SafetyMonitor`]'s sensor-fail-safe path
    /// triggers.
    pub fn set_battery(&mut self, level: f64) {
        self.set_battery_status(battery_status_from_scalar(level));
    }
}

impl SafetyReaders {
    fn battery_status(&mut self) -> BatteryStatus {
        self.battery.read()
    }

    fn contactor_status(&mut self) -> ContactorBankStatus {
        self.contactor.read()
    }

    fn field_status(&mut self) -> ProtectiveFieldStatus {
        self.fields.read()
    }

    /// Records the start-up check's verdict on `covered` devices in `inputs`, and
    /// publishes its steps as `devices` left them at `now_ms`.
    fn record_boot(
        &mut self,
        inputs: &SafetyInputs,
        devices: &DeviceWatch,
        (verdict, covered): (BootVerdict, usize),
        now_ms: u64,
    ) {
        inputs.record_boot(verdict, covered);
        self.boot_check.publish(devices.self_check(inputs, now_ms));
    }
}

impl std::fmt::Debug for SafetyInputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SafetyInputs")
            .field("battery_soc", &self.battery())
            .field("estop", &self.is_estop_requested())
            .finish_non_exhaustive()
    }
}

/// Build a minimal [`BatteryStatus`] from a scalar `SoC` reading.
///
/// Finite values are clamped to `[0, 1]`. `NaN` / infinite inputs are
/// preserved so that downstream [`SafetyMonitor::check`](probe_robot::safety::SafetyMonitor::check)
/// classifies them as `Emergency` via its sensor-fail-safe path.
fn battery_status_from_scalar(soc: f64) -> BatteryStatus {
    let sanitised = if soc.is_nan() || soc.is_infinite() {
        soc
    } else {
        soc.clamp(0.0, 1.0)
    };
    // Cast is safe: `sanitised` is either a value in `[0, 1]` or a
    // `NaN` / Inf sentinel; both survive an `f32` round-trip without
    // changing the alarm classification.
    #[allow(clippy::cast_possible_truncation)]
    let preferred_soc = sanitised as f32;
    BatteryStatus {
        preferred_soc,
        ..BatteryStatus::UNKNOWN
    }
}

/// Handle to a running safety thread.
///
/// Safety-critical state is accessed via methods to prevent accidental direct
/// mutation (e.g. clearing the latched grade back to "no alarm").
pub struct SafetyThreadHandle {
    join: Option<JoinHandle<()>>,
    pub(crate) heartbeat: Heartbeat,
    pub(crate) health: SharedHealth,
    pub(crate) inputs: std::sync::Arc<SafetyInputs>,
    feeds: Option<SafetyFeeds>,
}

impl SafetyThreadHandle {
    /// Get the heartbeat for supervisor monitoring.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Read the safety thread's whole latest cycle in one load — grade,
    /// motion envelope and health demand that belong to each other.
    ///
    /// **Callers that need more than one of the three must use this**, not two
    /// of the single-field accessors below: two loads can straddle a publish.
    #[must_use]
    pub fn health_snapshot(&self) -> RuntimeHealthSnapshot {
        self.health.snapshot()
    }

    /// Read the current safety grade.
    #[must_use]
    pub fn safety_grade(&self) -> Option<probe_robot::AlarmGrade> {
        self.health.grade()
    }

    /// Read the latest motion envelope published by the power-envelope
    /// monitor.
    #[must_use]
    pub fn motion_envelope(&self) -> MotionEnvelope {
        self.health.envelope()
    }

    /// Read the latest health demand record published alongside the
    /// alarm grade. Typically forwarded to fleet telemetry at 1–5 Hz.
    #[must_use]
    pub fn health_demand(&self) -> HealthDemand {
        self.health.demand()
    }

    /// Request E-Stop activation.
    pub fn request_estop(&self) {
        self.inputs.request_estop();
    }

    /// Get shared inputs — battery / contactor snapshot + E-Stop.
    ///
    /// Exposed so the control thread or async bridge can feed fresh
    /// telemetry into the safety loop without going through a helper
    /// layer each tick.
    #[must_use]
    pub fn inputs(&self) -> &std::sync::Arc<SafetyInputs> {
        &self.inputs
    }

    /// The feeds that publish battery and contactor snapshots into this
    /// thread, for the one producer that takes them; `None` once taken.
    pub fn take_feeds(&mut self) -> Option<SafetyFeeds> {
        self.feeds.take()
    }

    /// Clone of the shared health cell — exposed so downstream threads can
    /// take their own reader handle without going through the safety-thread
    /// handle every tick.
    #[must_use]
    pub fn health(&self) -> SharedHealth {
        self.health.clone()
    }
}

impl SafetyThreadHandle {
    /// Join the thread (blocks until it exits).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`](crate::error::RuntimeError::ThreadPanic)
    /// if the safety thread panicked before exiting.
    pub fn join(mut self) -> Result<(), crate::error::RuntimeError> {
        if let Some(handle) = self.join.take() {
            handle
                .join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "SafetyThread".into(),
                    message: format!("{e:?}"),
                })
        } else {
            Ok(())
        }
    }
}

/// Spawn the safety thread.
///
/// Returns a handle carrying the heartbeat, shared alarm / health
/// state, and the input channels used to feed battery / contactor
/// snapshots and E-Stop requests from other threads.
///
/// A brake device attached later ([`RobotProcess::attach_brake`]) is held on every
/// full-stop cycle and its faults join the cycle's alarms; see
/// [`brake_binding`].
///
/// [`RobotProcess::attach_brake`]: crate::RobotProcess::attach_brake
///
/// # Panics
/// Panics if the OS rejects spawning the safety worker thread — an
/// unrecoverable startup error.
// RATIONALE: `shutdown` is moved into the spawned thread's closure (alongside
// cloned `heartbeat` / `health` / `inputs`).
#[allow(clippy::needless_pass_by_value)]
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "process start-up: the OS refusing a thread means the robot process cannot run at all, and there is no degraded mode to return to a caller that has not finished starting; fresh inputs always have the loop's read slots. Documented under # Panics."
)]
pub fn spawn(config: SafetyThreadConfig, shutdown: ShutdownSignal) -> SafetyThreadHandle {
    let heartbeat = Heartbeat::new();
    let (publisher, health) = crate::thread::health_channel();
    let (inputs, mut feeds) = SafetyInputs::new(1.0);
    let inputs = std::sync::Arc::new(inputs);
    if let Some(judge) = &mut feeds.judge {
        judge.judge_by(JudgedBy {
            alarm_table: config.alarm_table,
            battery_temperature: config.battery_temperature,
            brakes_without_regen: config.power_envelope.brakes_without_regen,
        });
    }
    let boot_check = feeds
        .boot_check
        .take()
        .expect("fresh safety feeds hold the start-up check's writer");
    let readers = inputs
        .readers(boot_check)
        .expect("fresh safety inputs have the loop's read slots");

    let hb = heartbeat.clone();
    let inp = inputs.clone();

    let inputs_panic = inputs.clone();
    let shutdown_panic = shutdown.clone();
    let join = thread::Builder::new()
        .name("probe-safety".into())
        .spawn(move || {
            crate::realtime::enter_or_stop(crate::realtime::ThreadClass::Safety, &shutdown);
            let mut publisher = publisher;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                safety_loop(config, shutdown.clone(), hb, &mut publisher, &inp, readers);
            }));
            if result.is_err() {
                // Fail-safe: raise the Critical stop with the FULL_STOP envelope,
                // demand the brake held, and trigger shutdown on panic. One publish, so
                // a reader cannot catch the grade without the envelope that
                // belongs with it. The demand axis rides along
                // unchanged — consumers act on the alarm grade first.
                publisher.publish_safety_loop_stopped();
                // Shutdown before the verdict: a device thread that finds the verdict
                // finds the process stopping too, and the contactor bank's leaves its
                // request alone.
                shutdown_panic.trigger_for("SafetyThread panicked".to_owned());
                inputs_panic.demand_full_stop();
                tracing::error!(
                    "SafetyThread panicked — raised SAFETY_LOOP_STOPPED and triggered shutdown"
                );
            }
        })
        .expect("failed to spawn safety thread");

    SafetyThreadHandle {
        join: Some(join),
        heartbeat,
        health,
        inputs,
        feeds: Some(feeds),
    }
}

/// The monitor of `config`, judging the battery's temperature as `judged` has it.
fn monitor_of(config: &SafetyThreadConfig, judged: &JudgedBy) -> SafetyMonitor {
    let mut monitor = SafetyMonitor::new();
    if let Err(e) = monitor.set_battery_thresholds(
        config.battery_caution,
        config.battery_warning,
        config.battery_danger,
        config.battery_emergency,
    ) {
        tracing::error!(
            "SafetyThread: invalid battery thresholds — {e}. Using defaults as fail-safe."
        );
    }
    monitor.set_battery_temperature(judged.battery_temperature);
    monitor
}

/// The envelope of `config` with what may change while the loop runs as `judged` has it.
const fn power_envelope(config: &SafetyThreadConfig, judged: &JudgedBy) -> PowerEnvelope {
    PowerEnvelope::new(PowerEnvelopeConfig {
        brakes_without_regen: judged.brakes_without_regen,
        ..config.power_envelope
    })
    .with_battery_temperature(judged.battery_temperature)
}

// RATIONALE: thread body — every argument is owned for the worker thread's
// lifetime (config, shutdown handle, heartbeat publisher, shared state,
// input Arc). Borrowing is not an option across `thread::spawn`.
#[allow(clippy::needless_pass_by_value)]
fn safety_loop(
    config: SafetyThreadConfig,
    shutdown: ShutdownSignal,
    heartbeat: Heartbeat,
    health: &mut HealthPublisher,
    inputs: &SafetyInputs,
    mut readers: SafetyReaders,
) {
    let mut timer = TickTimer::from_ms(config.interval_ms).recording(heartbeat.ticks());
    let mut judged = readers.judged.read();
    let mut monitor = monitor_of(&config, &judged);
    let mut power_envelope = power_envelope(&config, &judged);
    let mut charge_progress = ChargeProgressMonitor::new(config.charge_progress);
    let soc_thresholds = config.soc_thresholds;
    let mut filter = AlarmFilter::new();
    let mut devices = DeviceWatch::new();
    let mut unreset = UnresetStops::default();
    // When the charge sequence last asked for the charge contactor closed.
    let mut charge_asked_ms: Option<u64> = None;
    let epoch = std::time::Instant::now();

    tracing::info!("SafetyThread started (interval={}ms)", config.interval_ms);

    while !shutdown.is_triggered() {
        let started = timer.begin();

        // One cycle under the allocation guard (ADR-078 P4): debug builds and
        // tests abort on a heap call here, release builds skip the check.
        assert_no_alloc(|| {
            // E-Stop is passed to `SafetyMonitor::check` as a parameter
            // rather than latched inside the monitor: `SafetyInputs` is
            // already the authoritative software E-Stop state (held until
            // `clear_estop()`), so mirroring the flag would only create a
            // second source of truth that can drift. The parameter path
            // produces the same worst-wins Emergency without any sync.
            if let Some(by) = readers.judged.read_fresh() {
                if by.battery_temperature != judged.battery_temperature {
                    monitor.set_battery_temperature(by.battery_temperature);
                }
                power_envelope = self::power_envelope(&config, &by);
                judged = by;
            }
            // The counts before what they clear: see `SafetyInputs::clear_estop_through`.
            let estop_clears = inputs.estop_clears();
            let resets = inputs.resets();
            let battery = readers.battery_status();
            let contactor = readers.contactor_status();
            let fields = readers.field_status();
            let estop = inputs.is_estop_requested();

            // Lossless: u64 milliseconds outlast any uptime.
            #[allow(clippy::cast_possible_truncation)]
            let now_ms = started.duration_since(epoch).as_millis() as u64;

            // Every source raises its codes; nothing grades on its own.
            let mut raw = ActiveAlarms::NONE;
            monitor.check_alarms(&battery, &contactor, estop, &mut raw);
            if inputs.charge_requested() {
                charge_asked_ms = Some(now_ms);
            }
            if charge_asked_ms.is_some_and(|at| now_ms.saturating_sub(at) < CHARGE_RELEASE_GRACE_MS)
            {
                raw.set(codes::INTERLOCK_CHARGE_CONTACTOR_CONDUCTING, false);
            }
            probe_robot::raise_field_alarms(&fields, &mut raw);
            let envelope = if inputs.charge_held()
                || inputs.held_at_charger()
                || contactor.charge_conducting()
            {
                MotionEnvelope::FULL_STOP
            } else {
                power_envelope.compute(&battery)
            };
            let progress_fault = charge_progress.update(&battery);
            if let Some(fault) = progress_fault {
                raw.raise(fault.code());
            }
            let demand = HealthDemand::from_signals(
                &battery,
                progress_fault,
                soc_thresholds,
                judged.battery_temperature,
            );
            // The brake's own fault joins before grading, so a brake that cannot
            // hold keeps the engage demand asserted on the next cycle.
            if let Some(code) = inputs.brake_fault().code() {
                raw.raise(code);
            }

            // A silent device's last values are not the device's: its code pauses.
            let (boot, covered) =
                devices.check(inputs, now_ms, (contactor.main_state, fields), &mut raw);
            inputs.raise_transfer_fault(&mut raw);
            inputs.raise_work_flags(&mut raw);
            inputs.raise_work_faults(&mut raw);
            inputs.raise_entry_reports(&mut raw);
            inputs.raise_host_health(&mut raw);
            inputs.raise_data_store(&mut raw);
            inputs.raise_fleet_link(&mut raw);
            let alarms = filter.apply(&raw, &judged.alarm_table, now_ms);
            inputs.note_safety_alarms(&alarms);
            let final_alarm = judged.alarm_table.worst(&alarms);
            let stops = unreset.cycle(resets, &alarms, &judged.alarm_table);
            inputs.decide_full_stop(
                brake_binding::engage_demanded(final_alarm, estop) || !stops.is_empty(),
                estop_clears,
            );

            let previous = health.last();
            if previous.grade != final_alarm {
                log_grade_change(previous.grade, final_alarm, battery.preferred_soc, estop);
            }

            // Publish the cycle's whole output as one value — a reader can never
            // pair this grade with the previous cycle's envelope.
            health.publish(RuntimeHealthSnapshot {
                grade: final_alarm,
                envelope,
                demand,
                estop_clears,
                alarms,
                stops,
                representative: judged.alarm_table.representative(&alarms),
                field_set: fields.active_set,
                field_warnings: fields.warnings,
            });
            // After the health that carries a failure's alarm: a control tick that
            // reads the start-up failed reads its Critical too, and never shows the
            // robot idle and unfaulted in between.
            readers.record_boot(inputs, &devices, (boot, covered), now_ms);
        });

        heartbeat.beat();
        timer.wait(started);
    }

    // Safe rest on shutdown: the brake stays held once the loop stops deciding.
    inputs.demand_full_stop();

    tracing::info!("SafetyThread shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_robot::{
        AlarmGrade, BmsProtectionFlags, ChargeDemand, ChargeState, ContactorState, ThermalDemand,
    };

    /// Block until the safety loop's heartbeat advances by at least
    /// `ticks` cycles, so assertions synchronise on real loop progress
    /// instead of a fixed wall-clock sleep (which is flaky under CI load).
    /// Each tick publishes its outputs before calling `heartbeat.beat()`,
    /// so once the counter has advanced past a state change the resulting
    /// outputs are guaranteed visible. Panics on a generous timeout so a
    /// genuinely stalled loop still fails the test instead of hanging.
    fn wait_for_ticks(handle: &SafetyThreadHandle, ticks: u64) {
        let target = handle.heartbeat().count() + ticks;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while handle.heartbeat().count() < target {
            assert!(
                std::time::Instant::now() < deadline,
                "safety heartbeat stalled at {} (target {target})",
                handle.heartbeat().count(),
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn watched(rail: PowerRail, first_answer_ms: u64) -> (SafetyInputs, Heartbeat) {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let heartbeat = Heartbeat::new();
        assert!(inputs.watch_device(WatchedDevice {
            name: "scan".into(),
            code: codes::SAFETY_SCANNER_COMM_LOSS,
            heartbeat: heartbeat.clone(),
            stale_ms: 1_000,
            first_answer_ms,
            rail,
            first_report: None,
        }));
        (inputs, heartbeat)
    }

    /// One check at `now_ms`: the verdict and the codes raised.
    fn look(
        watch: &mut DeviceWatch,
        inputs: &SafetyInputs,
        now_ms: u64,
        main_closed: bool,
    ) -> (BootVerdict, ActiveAlarms) {
        let mut raw = ActiveAlarms::NONE;
        let (verdict, _) = watch.check(
            inputs,
            now_ms,
            (
                main_closed.then_some(ContactorState::Closed),
                ProtectiveFieldStatus::UNKNOWN,
            ),
            &mut raw,
        );
        (verdict, raw)
    }

    /// One check at `now_ms` with the protective-stop device reporting `fields`, the
    /// main contactor open.
    fn look_at(
        watch: &mut DeviceWatch,
        inputs: &SafetyInputs,
        now_ms: u64,
        fields: ProtectiveFieldStatus,
    ) -> (BootVerdict, ActiveAlarms) {
        let mut raw = ActiveAlarms::NONE;
        let (verdict, _) = watch.check(inputs, now_ms, (None, fields), &mut raw);
        (verdict, raw)
    }

    fn indicator() -> WatchedDevice {
        WatchedDevice {
            name: "indicator".into(),
            code: codes::INDICATOR_COMM_LOSS,
            heartbeat: Heartbeat::new(),
            stale_ms: 1_000,
            first_answer_ms: 60_000,
            rail: PowerRail::Control,
            first_report: None,
        }
    }

    #[test]
    fn a_grade_change_is_a_warning_when_it_stands_the_robot_or_lets_it_go() {
        use AlarmGrade::{Caution, Danger, Emergency, Warning};
        // Into a standing grade, from any grade the robot drove under.
        for was in [None, Some(Caution), Some(Warning)] {
            assert!(stands_across(was, Some(Danger)), "{was:?} to Danger");
            assert!(stands_across(was, Some(Emergency)), "{was:?} to Emergency");
        }
        // Out of one, and between the two.
        assert!(stands_across(Some(Danger), None));
        assert!(stands_across(Some(Emergency), Some(Warning)));
        assert!(stands_across(Some(Danger), Some(Emergency)));
        assert!(stands_across(Some(Emergency), Some(Danger)));
        // Among the grades it keeps driving under, either way.
        for (was, now) in [
            (None, Some(Warning)),
            (Some(Warning), None),
            (None, Some(Caution)),
            (Some(Caution), Some(Warning)),
            (Some(Warning), Some(Caution)),
        ] {
            assert!(!stands_across(was, now), "{was:?} to {now:?}");
        }
    }

    /// The running loop takes new battery temperatures and a new alarm table whole: the
    /// alarm, the envelope and the demand on the fleet change together, so −15 °C stops
    /// the robot with an alarm or does neither.
    #[test]
    fn the_running_loop_judges_by_what_it_is_told_anew() {
        let shutdown = ShutdownSignal::new();
        let mut handle = spawn(
            SafetyThreadConfig {
                interval_ms: 1,
                ..SafetyThreadConfig::default()
            },
            shutdown.clone(),
        );
        let mut feeds = handle.take_feeds().expect("fresh");
        let mut judge = feeds.take_judge().expect("fresh");
        let reads = handle.inputs.judged();
        feeds.set_battery_status(BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: -15.0,
            ..BatteryStatus::UNKNOWN
        });
        wait_for_ticks(&handle, 3);
        let mut health = handle.health.subscribe().expect("a reader slot");
        let cold = health.snapshot();
        assert_eq!(cold.grade, Some(AlarmGrade::Emergency));
        assert!(cold.envelope.is_full_stop());

        let by = JudgedBy {
            battery_temperature: BatteryTemperatureLimits::new(55.0, 60.0, 65.0, -20.0).unwrap(),
            ..reads.now()
        };
        judge.judge_by(by);
        assert_eq!(reads.now(), by);
        wait_for_ticks(&handle, 3);
        let borne = health.snapshot();
        assert_eq!(borne.grade, None);
        assert!(!borne.envelope.is_full_stop());
        assert_eq!(borne.demand.thermal, ThermalDemand::None);

        feeds.set_battery_status(BatteryStatus {
            preferred_soc: 0.18,
            ..BatteryStatus::UNKNOWN
        });
        wait_for_ticks(&handle, 3);
        let low = codes::BATTERY_SOC_CAUTION;
        assert!(health.snapshot().alarms.contains(low));
        assert_eq!(health.snapshot().grade, Some(AlarmGrade::Caution));
        judge.judge_by(JudgedBy {
            alarm_table: by.alarm_table.with_grade(low, AlarmGrade::Danger),
            ..by
        });
        wait_for_ticks(&handle, 3);
        assert_eq!(health.snapshot().grade, Some(AlarmGrade::Danger));
        shutdown.trigger();
        handle.join().expect("no panic");
    }

    #[test]
    fn a_device_is_waited_for_until_its_time_and_then_faults_for_good() {
        let (inputs, heartbeat) = watched(PowerRail::Control, 5_000);
        let mut watch = DeviceWatch::new();
        assert_eq!(
            look(&mut watch, &inputs, 0, false),
            (BootVerdict::Pending, ActiveAlarms::NONE)
        );
        let (verdict, raw) = look(&mut watch, &inputs, 4_000, false);
        assert_eq!(verdict, BootVerdict::Pending);
        assert!(raw.is_empty(), "waiting, not lost: {raw:?}");

        let (verdict, raw) = look(&mut watch, &inputs, 5_001, false);
        assert_eq!(verdict, BootVerdict::Failed);
        assert!(raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT));

        heartbeat.beat();
        let (verdict, raw) = look(&mut watch, &inputs, 6_000, false);
        assert_eq!(
            verdict,
            BootVerdict::Failed,
            "a late answer does not clear it"
        );
        assert!(raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT));
    }

    #[test]
    fn a_device_that_answered_and_fell_silent_raises_its_own_code() {
        let (inputs, heartbeat) = watched(PowerRail::Control, 5_000);
        let mut watch = DeviceWatch::new();
        heartbeat.beat();
        assert_eq!(look(&mut watch, &inputs, 0, false).0, BootVerdict::Passed);
        let (verdict, raw) = look(&mut watch, &inputs, 1_500, false);
        assert_eq!(verdict, BootVerdict::Passed);
        assert!(raw.contains(codes::SAFETY_SCANNER_COMM_LOSS));
        assert!(!raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT));
    }

    /// A switch not heard from says nothing of where a person turned it: the mode is
    /// unknown from when its silence raises its code, not at a cycle or two missed, and
    /// what it reads again once it answers.
    #[test]
    fn a_switch_fallen_silent_leaves_the_mode_unknown_until_it_answers() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let heartbeat = Heartbeat::new();
        assert!(inputs.fit_switch());
        assert!(inputs.watch_device(WatchedDevice {
            name: "switch".into(),
            code: codes::OPERATING_SWITCH_COMM_LOSS,
            heartbeat: heartbeat.clone(),
            stale_ms: 1_000,
            first_answer_ms: 5_000,
            rail: PowerRail::Control,
            first_report: None,
        }));
        let mut watch = DeviceWatch::new();
        let mut mode_at = |now_ms| {
            let (_, raw) = look(&mut watch, &inputs, now_ms, false);
            let lost = raw.contains(codes::OPERATING_SWITCH_COMM_LOSS);
            (inputs.operating_mode(), lost)
        };
        inputs.store_switch(Some(SwitchPosition::Automatic));
        heartbeat.beat();
        assert_eq!(mode_at(0), (RobotModeState::Automatic, false));
        assert_eq!(
            mode_at(1_000),
            (RobotModeState::Automatic, false),
            "not lost yet"
        );
        assert_eq!(mode_at(1_020), (RobotModeState::Unknown, true));

        // Turned while nobody heard it.
        inputs.store_switch(Some(SwitchPosition::Manual));
        heartbeat.beat();
        assert_eq!(mode_at(1_040), (RobotModeState::Manual, false));
    }

    /// A BMS watched for its first report, as a BMS answers its cycle before it has
    /// telemetry.
    fn reporting_bms(first_answer_ms: u64) -> (SafetyInputs, Heartbeat, FirstReport) {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let heartbeat = Heartbeat::new();
        let first = FirstReport::default();
        assert!(inputs.watch_device(WatchedDevice {
            name: "bms".into(),
            code: codes::BMS_COMMUNICATION_LOST,
            heartbeat: heartbeat.clone(),
            stale_ms: 1_000,
            first_answer_ms,
            rail: PowerRail::Control,
            first_report: Some(first.clone()),
        }));
        (inputs, heartbeat, first)
    }

    #[test]
    fn a_device_that_beats_without_a_report_has_not_answered() {
        let (inputs, heartbeat, first) = reporting_bms(5_000);
        let mut watch = DeviceWatch::new();
        heartbeat.beat();
        let (verdict, raw) = look(&mut watch, &inputs, 4_000, false);
        assert_eq!(verdict, BootVerdict::Pending);
        assert!(raw.is_empty(), "waiting, not lost: {raw:?}");

        first.mark();
        heartbeat.beat();
        assert_eq!(
            look(&mut watch, &inputs, 4_500, false),
            (BootVerdict::Passed, ActiveAlarms::NONE)
        );
    }

    #[test]
    fn a_device_that_never_reports_in_its_time_faults_however_it_beats() {
        let (inputs, heartbeat, first) = reporting_bms(5_000);
        let mut watch = DeviceWatch::new();
        for now_ms in [0, 2_000, 4_000] {
            heartbeat.beat();
            assert_eq!(
                look(&mut watch, &inputs, now_ms, false).0,
                BootVerdict::Pending
            );
        }
        heartbeat.beat();
        let (verdict, raw) = look(&mut watch, &inputs, 5_001, false);
        assert_eq!(verdict, BootVerdict::Failed);
        assert!(raw.contains(codes::BMS_NO_REPORT_AT_BOOT));
        assert!(!raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT), "{raw:?}");
        assert!(!raw.contains(codes::BMS_COMMUNICATION_LOST), "{raw:?}");
        assert_eq!(
            watch.answers.and_then(|step| step.code),
            Some(codes::BMS_NO_REPORT_AT_BOOT)
        );

        first.mark();
        heartbeat.beat();
        let (verdict, raw) = look(&mut watch, &inputs, 6_000, false);
        assert_eq!(
            verdict,
            BootVerdict::Failed,
            "a late report does not clear it"
        );
        assert!(raw.contains(codes::BMS_NO_REPORT_AT_BOOT));
    }

    /// With the BMS and another device both missing, both alarms stand and the
    /// step names the general one, whichever was fitted first.
    #[test]
    fn two_kinds_of_missing_device_read_the_same_in_either_order() {
        for bms_first in [true, false] {
            let (inputs, _feeds) = SafetyInputs::new(1.0);
            let device = |code| WatchedDevice {
                name: "device".into(),
                code,
                heartbeat: Heartbeat::new(),
                stale_ms: 1_000,
                first_answer_ms: 5_000,
                rail: PowerRail::Control,
                first_report: None,
            };
            let mut codes = [
                codes::BMS_COMMUNICATION_LOST,
                codes::SAFETY_SCANNER_COMM_LOSS,
            ];
            if !bms_first {
                codes.reverse();
            }
            for code in codes {
                assert!(inputs.watch_device(device(code)));
            }
            let mut watch = DeviceWatch::new();
            look(&mut watch, &inputs, 0, false);
            let (_, raw) = look(&mut watch, &inputs, 5_001, false);
            assert!(raw.contains(codes::BMS_NO_REPORT_AT_BOOT));
            assert!(raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT));
            assert_eq!(
                watch.answers.and_then(|step| step.code),
                Some(codes::DEVICE_NO_ANSWER_AT_BOOT),
                "BMS first: {bms_first}"
            );
        }
    }

    #[test]
    fn a_failed_self_test_fails_start_up_for_good() {
        let (inputs, heartbeat) = watched(PowerRail::Control, 5_000);
        heartbeat.beat();
        let mut watch = DeviceWatch::new();
        let report = |self_test| ProtectiveFieldStatus {
            self_test,
            ..ProtectiveFieldStatus::UNKNOWN
        };
        for result in [SelfTest::NotReported, SelfTest::Passed] {
            assert_eq!(
                look_at(&mut watch, &inputs, 0, report(result)),
                (BootVerdict::Passed, ActiveAlarms::NONE),
                "{result:?} fails nothing"
            );
        }

        let (verdict, raw) = look_at(&mut watch, &inputs, 100, report(SelfTest::Failed));
        assert_eq!(verdict, BootVerdict::Failed);
        assert!(raw.contains(codes::SAFETY_SELF_TEST_FAILED));

        for result in [SelfTest::Passed, SelfTest::NotReported] {
            let (verdict, raw) = look_at(&mut watch, &inputs, 200, report(result));
            assert_eq!(verdict, BootVerdict::Failed, "{result:?} does not clear it");
            assert!(raw.contains(codes::SAFETY_SELF_TEST_FAILED));
        }
    }

    /// Inputs with a contactor bank that has a main contactor, tested at start-up.
    fn testing_the_main_contactor() -> SafetyInputs {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.fit_contactor();
        inputs.note_main_contactor(true);
        inputs.test_main_open();
        inputs
    }

    /// One check at `now_ms` with the bank reporting the main contactor `main`.
    fn look_main(
        watch: &mut DeviceWatch,
        inputs: &SafetyInputs,
        now_ms: u64,
        main: ContactorState,
    ) -> (BootVerdict, ActiveAlarms) {
        let mut raw = ActiveAlarms::NONE;
        let (verdict, _) = watch.check(
            inputs,
            now_ms,
            (Some(main), ProtectiveFieldStatus::UNKNOWN),
            &mut raw,
        );
        (verdict, raw)
    }

    #[test]
    fn a_main_contactor_found_open_passes_without_a_cut() {
        for found in [ContactorState::Open, ContactorState::PreCharging] {
            let inputs = testing_the_main_contactor();
            let mut watch = DeviceWatch::new();
            assert_eq!(
                look(&mut watch, &inputs, 0, false).0,
                BootVerdict::Pending,
                "no report yet"
            );
            assert_eq!(
                look_main(&mut watch, &inputs, 10, found),
                (BootVerdict::Passed, ActiveAlarms::NONE)
            );
            assert_ne!(inputs.main_cut_wanted(), Some(true), "{found:?}");
        }
    }

    #[test]
    fn a_main_contactor_found_closed_is_asked_open_and_the_cut_withdrawn_once_open() {
        let inputs = testing_the_main_contactor();
        let mut watch = DeviceWatch::new();
        assert_eq!(
            look_main(&mut watch, &inputs, 0, ContactorState::Closed).0,
            BootVerdict::Pending
        );
        assert_eq!(inputs.main_cut_wanted(), Some(true), "asked open");
        assert_eq!(
            look_main(&mut watch, &inputs, 100, ContactorState::Opening).0,
            BootVerdict::Pending,
            "dropping out is not yet open"
        );
        assert_eq!(inputs.main_cut_wanted(), Some(true));
        assert_eq!(
            look_main(&mut watch, &inputs, 200, ContactorState::Open),
            (BootVerdict::Passed, ActiveAlarms::NONE)
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true), "withdrawn");
        assert_eq!(
            look_main(&mut watch, &inputs, 300, ContactorState::Closed),
            (BootVerdict::Passed, ActiveAlarms::NONE),
            "closed again, as the PLC or a reset closes it, and not asked open again"
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true));
    }

    /// A main contactor found closed is asked open only once the protective-stop
    /// device has passed its self test, and never after it failed it or ran out of
    /// time: the steps after the self test run once the device has checked itself.
    #[test]
    fn a_main_contactor_found_closed_is_asked_open_only_after_the_self_test_passed() {
        let testing = || {
            let inputs = testing_the_main_contactor();
            let answered = FirstReport::default();
            answered.mark();
            assert!(inputs.fit_self_test(5_000, answered));
            (inputs, DeviceWatch::new())
        };
        let closed = |watch: &mut DeviceWatch, inputs: &SafetyInputs, now_ms, test| {
            let mut raw = ActiveAlarms::NONE;
            let main = Some(ContactorState::Closed);
            watch
                .check(inputs, now_ms, (main, report(test)), &mut raw)
                .0
        };

        let (inputs, mut watch) = testing();
        assert_eq!(
            closed(&mut watch, &inputs, 0, SelfTest::NotReported),
            BootVerdict::Pending
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true), "not while it tests");
        assert_eq!(watch.main_open.step, MainOpenStep::Waiting);
        closed(&mut watch, &inputs, 100, SelfTest::Passed);
        assert_eq!(inputs.main_cut_wanted(), Some(true), "once it passed");

        let (inputs, mut watch) = testing();
        assert_eq!(
            closed(&mut watch, &inputs, 0, SelfTest::Failed),
            BootVerdict::Failed
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true), "failed");

        let (inputs, mut watch) = testing();
        closed(&mut watch, &inputs, 0, SelfTest::NotReported);
        assert_eq!(
            closed(&mut watch, &inputs, 6_000, SelfTest::NotReported),
            BootVerdict::Failed
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true), "out of time");
        assert_eq!(watch.main_open.step, MainOpenStep::Waiting);

        // A device that does not declare a self test fails start-up all the same
        // when it reports a failed one.
        let inputs = testing_the_main_contactor();
        let mut watch = DeviceWatch::new();
        assert_eq!(
            closed(&mut watch, &inputs, 0, SelfTest::Failed),
            BootVerdict::Failed
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true), "failed undeclared");
    }

    #[test]
    fn a_main_contactor_that_stays_closed_is_welded_for_good() {
        let inputs = testing_the_main_contactor();
        let mut watch = DeviceWatch::new();
        look_main(&mut watch, &inputs, 0, ContactorState::Closed);
        assert_eq!(
            look_main(
                &mut watch,
                &inputs,
                MAIN_OPEN_TEST_MS,
                ContactorState::Closed
            )
            .0,
            BootVerdict::Pending
        );
        let (verdict, raw) = look_main(
            &mut watch,
            &inputs,
            MAIN_OPEN_TEST_MS + 1,
            ContactorState::Closed,
        );
        assert_eq!(verdict, BootVerdict::Failed);
        assert!(raw.contains(codes::CONTACTOR_WELD_DETECTED));
        assert_ne!(
            inputs.main_cut_wanted(),
            Some(true),
            "a full stop asks for the cut from here"
        );
        let (verdict, raw) = look_main(&mut watch, &inputs, 9_000, ContactorState::Open);
        assert_eq!(
            verdict,
            BootVerdict::Failed,
            "a late open does not clear it"
        );
        assert!(raw.contains(codes::CONTACTOR_WELD_DETECTED));
    }

    #[test]
    fn a_main_contactor_dropping_out_or_in_a_fault_is_neither_open_nor_welded() {
        for state in [ContactorState::Opening, ContactorState::Fault] {
            let inputs = testing_the_main_contactor();
            let mut watch = DeviceWatch::new();
            assert_eq!(
                look_main(&mut watch, &inputs, 0, state).0,
                BootVerdict::Pending
            );
            assert_ne!(
                inputs.main_cut_wanted(),
                Some(true),
                "{state:?} is not asked open"
            );

            look_main(&mut watch, &inputs, 10, ContactorState::Closed);
            let (verdict, raw) = look_main(&mut watch, &inputs, 10_000, state);
            assert_eq!(verdict, BootVerdict::Pending, "{state:?} past its time");
            assert!(!raw.contains(codes::CONTACTOR_WELD_DETECTED));
        }
    }

    #[test]
    fn a_silent_bank_is_not_taken_for_welded() {
        let inputs = testing_the_main_contactor();
        let mut check = MainOpenCheck::default();
        let mut quiet = ActiveAlarms::NONE;
        // No self test to wait for: the cut may be asked for at once.
        let closed = (Some(ContactorState::Closed), true);
        check.judge(BootVerdict::Passed, &inputs, closed, 0, &mut quiet);
        let mut lost = ActiveAlarms::NONE;
        lost.raise(codes::CONTACTOR_CONTROLLER_COMM_LOSS);
        assert_eq!(
            check.judge(BootVerdict::Passed, &inputs, closed, 5_000, &mut lost),
            BootVerdict::Pending
        );
        assert!(!lost.contains(codes::CONTACTOR_WELD_DETECTED));
        let mut back = ActiveAlarms::NONE;
        assert_eq!(
            check.judge(
                BootVerdict::Passed,
                &inputs,
                closed,
                5_000 + MAIN_OPEN_TEST_MS,
                &mut back
            ),
            BootVerdict::Pending,
            "timed again from the bank's return"
        );
        assert_eq!(
            check.judge(
                BootVerdict::Passed,
                &inputs,
                closed,
                5_001 + MAIN_OPEN_TEST_MS,
                &mut back
            ),
            BootVerdict::Failed
        );
    }

    /// One judgement of `check` at `now_ms` with the contactor `main` and `raw` as the
    /// cycle raised it so far; returns what it left raised.
    fn judge_main(
        check: &mut MainOpenCheck,
        inputs: &SafetyInputs,
        main: ContactorState,
        now_ms: u64,
        mut raw: ActiveAlarms,
    ) -> ActiveAlarms {
        check.judge(
            BootVerdict::Passed,
            inputs,
            (Some(main), true),
            now_ms,
            &mut raw,
        );
        raw
    }

    #[test]
    fn after_start_up_a_full_stop_finds_a_welded_main_contactor_for_good() {
        let inputs = testing_the_main_contactor();
        let mut check = MainOpenCheck::default();
        let quiet = ActiveAlarms::NONE;
        judge_main(&mut check, &inputs, ContactorState::Open, 0, quiet);
        assert_eq!(check.step, MainOpenStep::Seen, "start-up saw it open");

        inputs.decide_full_stop(true, inputs.estop_clears());
        let at = |ms| 1_000 + ms;
        let raw = judge_main(&mut check, &inputs, ContactorState::Closed, at(0), quiet);
        assert!(!raw.contains(codes::CONTACTOR_WELD_DETECTED));
        let raw = judge_main(
            &mut check,
            &inputs,
            ContactorState::Closed,
            at(MAIN_OPEN_TEST_MS),
            quiet,
        );
        assert!(
            !raw.contains(codes::CONTACTOR_WELD_DETECTED),
            "within its time"
        );
        let raw = judge_main(
            &mut check,
            &inputs,
            ContactorState::Closed,
            at(MAIN_OPEN_TEST_MS + 1),
            quiet,
        );
        assert!(raw.contains(codes::CONTACTOR_WELD_DETECTED));

        let raw = judge_main(&mut check, &inputs, ContactorState::Open, at(9_000), quiet);
        assert!(
            raw.contains(codes::CONTACTOR_WELD_DETECTED),
            "a late open does not clear it"
        );
    }

    #[test]
    fn a_main_contactor_that_opens_within_its_time_is_not_welded() {
        let inputs = testing_the_main_contactor();
        let mut check = MainOpenCheck::default();
        let quiet = ActiveAlarms::NONE;
        judge_main(&mut check, &inputs, ContactorState::Open, 0, quiet);
        // Standing closed with no cut asked is no weld either.
        let raw = judge_main(&mut check, &inputs, ContactorState::Closed, 10_000, quiet);
        assert!(!raw.contains(codes::CONTACTOR_WELD_DETECTED));

        inputs.decide_full_stop(true, inputs.estop_clears());
        judge_main(&mut check, &inputs, ContactorState::Closed, 11_000, quiet);
        judge_main(&mut check, &inputs, ContactorState::Opening, 11_500, quiet);
        let raw = judge_main(&mut check, &inputs, ContactorState::Open, 20_000, quiet);
        assert!(!raw.contains(codes::CONTACTOR_WELD_DETECTED));
    }

    #[test]
    fn a_bank_silent_through_a_cut_times_it_again_from_its_return() {
        let inputs = testing_the_main_contactor();
        let mut check = MainOpenCheck::default();
        let quiet = ActiveAlarms::NONE;
        judge_main(&mut check, &inputs, ContactorState::Open, 0, quiet);
        inputs.decide_full_stop(true, inputs.estop_clears());
        judge_main(&mut check, &inputs, ContactorState::Closed, 1_000, quiet);
        let mut lost = ActiveAlarms::NONE;
        lost.raise(codes::CONTACTOR_CONTROLLER_COMM_LOSS);
        let raw = judge_main(&mut check, &inputs, ContactorState::Closed, 6_000, lost);
        assert!(
            !raw.contains(codes::CONTACTOR_WELD_DETECTED),
            "its last report is old"
        );
        let back = 6_000 + MAIN_OPEN_TEST_MS;
        let raw = judge_main(&mut check, &inputs, ContactorState::Closed, back, quiet);
        assert!(
            !raw.contains(codes::CONTACTOR_WELD_DETECTED),
            "timed from its return"
        );
        let raw = judge_main(&mut check, &inputs, ContactorState::Closed, back + 1, quiet);
        assert!(raw.contains(codes::CONTACTOR_WELD_DETECTED));
    }

    /// A PLC that does not take the cut request keeps the contactor closed through a
    /// full stop, as it was told: no weld.
    #[test]
    fn a_model_whose_plc_takes_no_cut_request_never_finds_a_weld() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.fit_contactor();
        inputs.note_main_contactor(true);
        let mut check = MainOpenCheck::default();
        inputs.decide_full_stop(true, inputs.estop_clears());
        for now in [0, 5_000, 60_000] {
            let raw = judge_main(
                &mut check,
                &inputs,
                ContactorState::Closed,
                now,
                ActiveAlarms::NONE,
            );
            assert!(!raw.contains(codes::CONTACTOR_WELD_DETECTED), "{now}");
        }
    }

    #[test]
    fn a_main_contactor_not_tested_leaves_the_verdict_alone() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.fit_contactor();
        inputs.note_main_contactor(true);
        let mut watch = DeviceWatch::new();
        assert_eq!(
            look_main(&mut watch, &inputs, 0, ContactorState::Closed),
            (BootVerdict::Passed, ActiveAlarms::NONE)
        );
        assert_ne!(inputs.main_cut_wanted(), Some(true));
    }

    #[test]
    fn a_device_whose_power_is_cut_before_it_answers_is_timed_again_from_the_closing() {
        let (inputs, _heartbeat) = watched(PowerRail::MainContactor, 1_000);
        inputs.fit_contactor();
        let mut watch = DeviceWatch::new();
        look(&mut watch, &inputs, 0, true);
        look(&mut watch, &inputs, 500, false);
        let (verdict, raw) = look(&mut watch, &inputs, 1_600, false);
        assert_eq!(verdict, BootVerdict::Pending, "no power, no time");
        assert!(raw.is_empty(), "{raw:?}");
        look(&mut watch, &inputs, 1_700, true);
        assert_eq!(
            look(&mut watch, &inputs, 2_700, true).0,
            BootVerdict::Pending
        );
        let (verdict, raw) = look(&mut watch, &inputs, 2_701, true);
        assert_eq!(verdict, BootVerdict::Failed);
        assert!(raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT));
    }

    #[test]
    fn a_device_behind_the_main_contactor_is_timed_from_the_contactor_closing() {
        let (inputs, _heartbeat) = watched(PowerRail::MainContactor, 1_000);
        inputs.fit_contactor();
        inputs.close_assembly();
        let mut watch = DeviceWatch::new();
        assert_eq!(look(&mut watch, &inputs, 0, false).0, BootVerdict::Pending);
        assert_eq!(
            look(&mut watch, &inputs, 60_000, false),
            (BootVerdict::Pending, ActiveAlarms::NONE),
            "the contactor is open: its time has not started"
        );
        assert_eq!(
            look(&mut watch, &inputs, 61_000, true).0,
            BootVerdict::Pending
        );
        assert_eq!(
            look(&mut watch, &inputs, 62_001, true).0,
            BootVerdict::Failed
        );

        // Without a contactor device to report it, the time runs from the assembly.
        let (inputs, _heartbeat) = watched(PowerRail::MainContactor, 1_000);
        let mut watch = DeviceWatch::new();
        assert_eq!(
            look(&mut watch, &inputs, 0, false),
            (BootVerdict::Pending, ActiveAlarms::NONE)
        );
        inputs.close_assembly();
        look(&mut watch, &inputs, 60_000, false);
        assert_eq!(
            look(&mut watch, &inputs, 61_000, false).0,
            BootVerdict::Pending
        );
        assert_eq!(
            look(&mut watch, &inputs, 61_001, false).0,
            BootVerdict::Failed
        );
    }

    #[test]
    fn a_contactor_attached_after_the_first_check_still_times_its_devices_from_closing() {
        let (inputs, _heartbeat) = watched(PowerRail::MainContactor, 1_000);
        let mut watch = DeviceWatch::new();
        assert_eq!(look(&mut watch, &inputs, 0, false).0, BootVerdict::Pending);
        inputs.fit_contactor();
        inputs.close_assembly();
        assert_eq!(
            look(&mut watch, &inputs, 60_000, false),
            (BootVerdict::Pending, ActiveAlarms::NONE),
            "the contactor is open: its time has not started"
        );
        assert_eq!(
            look(&mut watch, &inputs, 61_000, true).0,
            BootVerdict::Pending
        );
        assert_eq!(
            look(&mut watch, &inputs, 62_001, true).0,
            BootVerdict::Failed
        );
    }

    #[test]
    fn a_verdict_is_published_on_the_devices_its_check_looked_at() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let mut watch = DeviceWatch::new();
        let mut raw = ActiveAlarms::NONE;
        let (verdict, covered) =
            watch.check(&inputs, 0, (None, ProtectiveFieldStatus::UNKNOWN), &mut raw);
        assert_eq!((verdict, covered), (BootVerdict::Passed, 0));
        // Registered between the check and its publication.
        assert!(inputs.watch_device(indicator()));
        inputs.record_boot(verdict, covered);
        assert_eq!(inputs.boot_verdict(), BootVerdict::Pending);
    }

    /// A loss between two reads shows in the count even when a good read came after it,
    /// and the count wraps without touching the button.
    #[test]
    fn a_lost_panel_reads_no_button_and_counts_the_loss() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        assert_eq!(inputs.reset_button(), (None, 0));
        inputs.store_reset_button(Some(true));
        assert_eq!(inputs.reset_button(), (Some(true), 0));
        inputs.lose_reset_button();
        assert_eq!(inputs.reset_button(), (None, 1));
        inputs.store_reset_button(Some(false));
        assert_eq!(inputs.reset_button(), (Some(false), 1));
        for _ in 0..63 {
            inputs.lose_reset_button();
        }
        inputs.store_reset_button(Some(true));
        assert_eq!(inputs.reset_button(), (Some(true), 0));
    }

    #[test]
    fn no_device_is_watched_once_the_devices_are_assembled() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        assert!(inputs.watch_device(indicator()));
        inputs.close_assembly();
        assert!(!inputs.watch_device(indicator()));
        assert_eq!(inputs.watched_count(), 1);
    }

    #[test]
    fn a_failing_store_raises_its_warning_until_every_store_writes_again() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_data_store(&mut raw);
            raw.contains(codes::ROBOT_DATA_STORE_FAILED)
        };
        assert!(!raised());
        inputs.set_data_store_failed(DataStore::Counters, true);
        inputs.set_data_store_failed(DataStore::DockMarker, true);
        assert!(raised());
        inputs.set_data_store_failed(DataStore::Counters, false);
        assert!(raised(), "the dock marker still fails");
        inputs.set_data_store_failed(DataStore::DockMarker, false);
        assert!(!raised());
        inputs.set_data_store_failed(DataStore::Frontier, true);
        assert!(raised(), "the kept work fails");
        inputs.set_data_store_failed(DataStore::Frontier, false);
        assert!(!raised());
        assert_eq!(
            codes::ROBOT_DATA_STORE_FAILED.spec().grade,
            probe_robot::AlarmGrade::Warning
        );
    }

    #[test]
    fn a_lost_fleet_link_raises_its_caution_until_the_link_says_it_is_back() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_fleet_link(&mut raw);
            raw.contains(codes::FLEET_LINK_LOST)
        };
        assert!(!raised());
        inputs.set_fleet_link_lost(true);
        assert!(raised());
        inputs.set_fleet_link_lost(false);
        assert!(!raised());
        assert_eq!(
            codes::FLEET_LINK_LOST.spec().grade,
            probe_robot::AlarmGrade::Caution,
            "a robot off its fleet slows a little and goes on within its release"
        );
    }

    /// Start-up waits for the release switches to report the brake held, when the
    /// model asks for it; an engage timeout reported first fails it until restarted,
    /// and one after the hold was seen is the brake fault's own business.
    #[test]
    fn start_up_waits_for_the_brake_held_and_fails_on_an_engage_timeout_first() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let mut check = BrakeHoldCheck::default();
        assert_eq!(
            check.judge(BootVerdict::Passed, &inputs),
            BootVerdict::Passed,
            "a model that does not ask"
        );
        inputs.check_brake_hold();
        assert_eq!(
            check.judge(BootVerdict::Passed, &inputs),
            BootVerdict::Pending
        );
        assert_eq!(
            check.judge(BootVerdict::Failed, &inputs),
            BootVerdict::Failed,
            "a device that never answered fails it as before"
        );
        inputs.store_brake_held(true);
        assert_eq!(
            check.judge(BootVerdict::Pending, &inputs),
            BootVerdict::Pending
        );
        assert_eq!(
            check.judge(BootVerdict::Passed, &inputs),
            BootVerdict::Passed
        );
        inputs.store_brake_held(false);
        inputs.store_brake_fault(BrakeFault::EngageTimeout);
        for _ in 0..3 {
            assert_eq!(
                check.judge(BootVerdict::Passed, &inputs),
                BootVerdict::Passed,
                "once held, later faults are the brake's own alarms"
            );
        }

        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let mut check = BrakeHoldCheck::default();
        inputs.check_brake_hold();
        inputs.store_brake_fault(BrakeFault::EngageTimeout);
        assert_eq!(
            check.judge(BootVerdict::Passed, &inputs),
            BootVerdict::Failed
        );
        inputs.store_brake_fault(BrakeFault::None);
        inputs.store_brake_held(true);
        for _ in 0..3 {
            assert_eq!(
                check.judge(BootVerdict::Passed, &inputs),
                BootVerdict::Failed,
                "until the process restarts"
            );
        }
    }

    /// A carrier whose load sensor reads it empty.
    fn empty_carrier() -> crate::attachment_runtime::SharedSnapshot {
        let carrier = crate::attachment_runtime::SharedSnapshot::default();
        carrier.set(crate::teleop_interlock::AttachmentSnapshot {
            loaded: Some(false),
            ..crate::teleop_interlock::AttachmentSnapshot::default()
        });
        carrier
    }

    /// A robot ready for the brake release test as `adjust` leaves it: level, nothing
    /// on its load sensor, its safety fields clear with their set confirmed, no stop
    /// demanded, not docked, its brakes reported engaged by their switches, as the
    /// checks that move nothing have just seen. Returns its field frame.
    fn release_scene(
        adjust: impl FnOnce(&SafetyInputs, &mut ReleaseTestPlan, &mut ProtectiveFieldStatus),
    ) -> (SafetyInputs, ProtectiveFieldStatus) {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.fit_brake();
        inputs.store_brake_held(true);
        inputs.store_imu_tilt(Some(0.0));
        inputs.decide_full_stop(false, inputs.estop_clears());
        let mut plan = ReleaseTestPlan {
            level_limit_rad: 2.0_f64.to_radians(),
            load: vec![empty_carrier(), empty_carrier()],
            docked: false,
        };
        let mut fields = ProtectiveFieldStatus {
            active_set: Some(0),
            ..ProtectiveFieldStatus::UNKNOWN
        };
        adjust(&inputs, &mut plan, &mut fields);
        assert!(inputs.plan_release_test(plan));
        (inputs, fields)
    }

    /// The release scene with its IMU watched, silent after one level reading, and
    /// a second device that answers late.
    fn release_scene_watching_the_imu() -> (SafetyInputs, ProtectiveFieldStatus, Heartbeat) {
        let (inputs, fields) = release_scene(|_, _, _| {});
        let imu = Heartbeat::new();
        let other = Heartbeat::new();
        for (name, code, heartbeat) in [
            ("imu", codes::IMU_COMM_LOSS, &imu),
            ("indicator", codes::INDICATOR_COMM_LOSS, &other),
        ] {
            assert!(inputs.watch_device(WatchedDevice {
                name: name.into(),
                code,
                heartbeat: heartbeat.clone(),
                stale_ms: 1_000,
                first_answer_ms: 60_000,
                rail: PowerRail::Control,
                first_report: None,
            }));
        }
        imu.beat();
        (inputs, fields, other)
    }

    #[test]
    fn a_silent_imu_reads_no_tilt_and_the_brakes_are_not_released_on_its_last_reading() {
        let (inputs, fields, other) = release_scene_watching_the_imu();
        let mut watch = DeviceWatch::new();
        let mut raw = ActiveAlarms::NONE;
        watch.check(&inputs, 0, (None, fields), &mut raw);
        assert!(
            !inputs.brake_test_release_asked(),
            "the other device has not answered"
        );

        other.beat();
        let mut raw = ActiveAlarms::NONE;
        watch.check(&inputs, 1_501, (None, fields), &mut raw);
        assert!(raw.contains(codes::IMU_COMM_LOSS));
        assert!(
            !inputs.brake_test_release_asked(),
            "not released on the IMU's last reading"
        );
    }

    #[test]
    fn an_imu_falling_silent_during_the_release_engages_the_brakes_again() {
        let (inputs, fields, other) = release_scene_watching_the_imu();
        other.beat();
        let mut watch = DeviceWatch::new();
        let mut raw = ActiveAlarms::NONE;
        watch.check(&inputs, 0, (None, fields), &mut raw);
        assert!(
            inputs.brake_test_release_asked(),
            "a current IMU lets it run"
        );

        other.beat();
        let mut raw = ActiveAlarms::NONE;
        watch.check(&inputs, 1_001, (None, fields), &mut raw);
        assert!(raw.contains(codes::IMU_COMM_LOSS));
        assert!(!inputs.brake_test_release_asked(), "engaged again at once");
    }

    /// The brakes report released, by their state and their switches.
    fn release(inputs: &SafetyInputs) {
        inputs.store_brakes_released(true);
        inputs.store_brake_held(false);
    }

    fn raised(raw: &ActiveAlarms) -> [bool; 2] {
        [
            raw.contains(codes::BRAKE_REENGAGE_UNCONFIRMED),
            raw.contains(codes::BRAKE_ENGAGE_TIMEOUT),
        ]
    }

    /// Once the checks that move nothing pass, the test releases the brakes, and
    /// once their switches report them released, engages them again; start-up waits
    /// for it and passes once the switches report them engaged.
    #[test]
    fn the_brake_release_test_releases_the_brakes_and_engages_them_again() {
        let (inputs, fields) = release_scene(|_, _, _| {});
        let mut test = ReleaseTest::default();
        let mut judge = |verdict, now| {
            let mut raw = ActiveAlarms::NONE;
            // As the safety loop runs it, before the test, through it and after it.
            let verdict = assert_no_alloc(|| test.judge(verdict, &inputs, fields, now, &mut raw));
            (verdict, raised(&raw))
        };
        assert_eq!(judge(BootVerdict::Pending, 0).0, BootVerdict::Pending);
        assert!(
            !inputs.brake_test_release_asked(),
            "not before the checks that move nothing"
        );
        assert_eq!(judge(BootVerdict::Passed, 10).0, BootVerdict::Pending);
        assert!(inputs.brake_test_release_asked());
        release(&inputs);
        assert_eq!(judge(BootVerdict::Passed, 20).0, BootVerdict::Pending);
        assert!(
            !inputs.brake_test_release_asked(),
            "held again once seen released"
        );
        inputs.store_brakes_released(false);
        assert_eq!(
            judge(BootVerdict::Passed, 30).0,
            BootVerdict::Pending,
            "until the switches say so"
        );
        inputs.store_brake_held(true);
        for now in [40, 50] {
            assert_eq!(
                judge(BootVerdict::Passed, now),
                (BootVerdict::Passed, [false, false])
            );
        }
    }

    /// A load sensor that first reads as the test is judged, a payload aboard, is unread or
    /// reads it: never neither.
    #[test]
    fn a_payload_first_read_as_the_release_test_is_judged_holds_the_brakes() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut sensor = None;
        let (inputs, fields) = release_scene(|_, plan, _| sensor = plan.load.last().cloned());
        let sensor = sensor.expect("a load sensor");
        let read = |loaded| {
            sensor.set(crate::teleop_interlock::AttachmentSnapshot {
                loaded,
                ..Default::default()
            });
        };
        read(None);
        let plan = inputs.release_test.get().expect("the plan");
        let judged = AtomicBool::new(false);
        let went = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !judged.load(Ordering::Acquire) {
                    read(Some(true));
                    read(None);
                }
            });
            let went = (0..2_000_000)
                .filter(|_| readiness(plan, &inputs, fields, true) == Readiness::Go)
                .count();
            judged.store(true, Ordering::Release);
            went
        });
        assert_eq!(went, 0, "released with a payload aboard");
    }

    /// A test that cannot run leaves the brakes held and the warning standing, and
    /// start-up goes on: at once for a condition that lasts, past the wait for one
    /// that may come. The warning clears once the robot is seen to release
    /// its brakes and engage them again.
    #[test]
    fn a_brake_release_test_that_cannot_run_is_unconfirmed_until_a_release_and_engage_are_seen() {
        type Adjust = fn(&SafetyInputs, &mut ReleaseTestPlan, &mut ProtectiveFieldStatus);
        let cases: [(&str, bool, Adjust); 9] = [
            ("tilted", true, |i, _, _| {
                i.store_imu_tilt(Some(3.0_f64.to_radians()));
            }),
            ("tilt unread", true, |i, _, _| i.store_imu_tilt(None)),
            ("loaded", true, |_, p, _| {
                if let Some(load) = p.load.last() {
                    load.set(crate::teleop_interlock::AttachmentSnapshot {
                        loaded: Some(true),
                        ..crate::teleop_interlock::AttachmentSnapshot::default()
                    });
                }
            }),
            ("load unknown", true, |_, p, _| {
                if let Some(load) = p.load.last() {
                    load.set(crate::teleop_interlock::AttachmentSnapshot::default());
                }
            }),
            ("no load sensor", false, |_, p, _| p.load.clear()),
            ("docked", false, |_, p, _| p.docked = true),
            ("something in a warning field", true, |_, _, f| {
                f.warnings = 1;
            }),
            ("the field set unconfirmed", true, |_, _, f| {
                f.active_set = None;
            }),
            ("a stop demanded", true, |i, _, _| {
                i.decide_full_stop(true, i.estop_clears());
            }),
        ];
        for (case, waited, adjust) in cases {
            let (inputs, fields) = release_scene(adjust);
            let mut test = ReleaseTest::default();
            let mut judge = |now| {
                let mut raw = ActiveAlarms::NONE;
                (
                    test.judge(BootVerdict::Passed, &inputs, fields, now, &mut raw),
                    raised(&raw),
                )
            };
            let start = if waited {
                assert_eq!(judge(0), (BootVerdict::Pending, [false, false]), "{case}");
                assert_eq!(
                    judge(RELEASE_TEST_READ_MS),
                    (BootVerdict::Pending, [false, false]),
                    "{case}: waited for"
                );
                RELEASE_TEST_READ_MS + 1
            } else {
                0
            };
            assert_eq!(judge(start), (BootVerdict::Passed, [true, false]), "{case}");
            assert!(!inputs.brake_test_release_asked(), "{case}: never released");
            release(&inputs);
            assert_eq!(
                judge(start + 10).1,
                [true, false],
                "{case}: released, not yet engaged"
            );
            inputs.store_brakes_released(false);
            inputs.store_brake_held(true);
            assert_eq!(judge(start + 20).1, [false, false], "{case}: engaged again");
            assert_eq!(judge(start + 30).1, [false, false], "{case}");
        }
    }

    /// A condition read late, within the wait, still lets the test run.
    #[test]
    fn a_condition_read_within_the_wait_lets_the_test_run() {
        let (inputs, fields) = release_scene(|i, _, _| i.store_imu_tilt(None));
        let mut test = ReleaseTest::default();
        let mut raw = ActiveAlarms::NONE;
        test.judge(BootVerdict::Passed, &inputs, fields, 0, &mut raw);
        inputs.store_imu_tilt(Some(0.0));
        assert_eq!(
            test.judge(BootVerdict::Passed, &inputs, fields, 100, &mut raw),
            BootVerdict::Pending
        );
        assert!(inputs.brake_test_release_asked());
    }

    /// Brakes told to engage again that do not, by their switches in time or by the
    /// engage timeout reported, fail start-up with `BRAKE_ENGAGE_TIMEOUT` for good.
    #[test]
    fn brakes_that_do_not_engage_again_fail_start_up() {
        for reported in [false, true] {
            let (inputs, fields) = release_scene(|_, _, _| {});
            let mut test = ReleaseTest::default();
            let mut judge = |now| {
                let mut raw = ActiveAlarms::NONE;
                (
                    test.judge(BootVerdict::Passed, &inputs, fields, now, &mut raw),
                    raised(&raw),
                )
            };
            judge(0);
            release(&inputs);
            judge(10);
            assert_eq!(
                judge(10 + RELEASE_TEST_STEP_MS).0,
                BootVerdict::Pending,
                "within its time"
            );
            let late = if reported {
                inputs.store_brake_fault(BrakeFault::EngageTimeout);
                20 + RELEASE_TEST_STEP_MS
            } else {
                11 + RELEASE_TEST_STEP_MS
            };
            assert_eq!(
                judge(late),
                (BootVerdict::Failed, [false, true]),
                "reported {reported}"
            );
            inputs.store_brake_held(true);
            assert_eq!(
                judge(late + 10),
                (BootVerdict::Failed, [false, true]),
                "until restarted"
            );
        }
    }

    /// Brakes not seen released in time, or a condition that breaks on the way, are
    /// engaged again at once; the test then counts as not run.
    #[test]
    fn a_release_not_seen_or_cut_short_is_engaged_again_and_unconfirmed() {
        for cut_short in [false, true] {
            let (inputs, mut fields) = release_scene(|_, _, _| {});
            let mut test = ReleaseTest::default();
            let mut raw = ActiveAlarms::NONE;
            test.judge(BootVerdict::Passed, &inputs, fields, 0, &mut raw);
            assert!(inputs.brake_test_release_asked());
            inputs.store_brake_held(false);
            let now = if cut_short {
                fields.sw_protective = true;
                10
            } else {
                1 + RELEASE_TEST_STEP_MS
            };
            assert_eq!(
                test.judge(BootVerdict::Passed, &inputs, fields, now, &mut raw),
                BootVerdict::Pending
            );
            assert!(
                !inputs.brake_test_release_asked(),
                "held again, cut short {cut_short}"
            );
            inputs.store_brake_held(true);
            let mut raw = ActiveAlarms::NONE;
            assert_eq!(
                test.judge(BootVerdict::Passed, &inputs, fields, now + 10, &mut raw),
                BootVerdict::Passed
            );
            assert_eq!(raised(&raw), [true, false], "cut short {cut_short}");
        }
    }

    /// What a work fault asks of people the robot cannot read back, so the catalog
    /// says a person clears it.
    #[test]
    fn a_work_faults_code_is_cleared_by_a_person() {
        for fault in WorkFault::ALL {
            let spec = &probe_robot::alarm::CATALOG[fault.code().index()];
            assert_eq!(
                spec.clears,
                probe_robot::alarm::Clears::Reset,
                "{}",
                spec.name
            );
        }
    }

    #[test]
    fn a_work_fault_raises_its_alarm_until_a_person_resets_after_it() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_work_faults(&mut raw);
            WorkFault::ALL.map(|fault| raw.contains(fault.code()))
        };
        inputs.clear_estop();
        assert_eq!(
            raised(),
            [false; 9],
            "a reset with nothing reported raises nothing"
        );
        inputs.report_work_fault(WorkFault::LiftShort);
        assert_eq!(
            raised(),
            [true, false, false, false, false, false, false, false, false]
        );
        assert_eq!(
            raised(),
            [true, false, false, false, false, false, false, false, false],
            "it stands with nothing more said"
        );
        for fault in [
            WorkFault::LoadMismatch,
            WorkFault::HaltedInDock,
            WorkFault::LegUndrivable,
            WorkFault::LegMissed,
            WorkFault::LegDeviated,
            WorkFault::ChargeContactorNotOpen,
            WorkFault::SteerCheckFailed,
            WorkFault::HaltedInDoor,
        ] {
            inputs.report_work_fault(fault);
        }
        assert_eq!(raised(), [true; 9], "each stands on its own");
        inputs.clear_estop();
        assert_eq!(raised(), [false; 9]);
        inputs.report_work_fault(WorkFault::LoadMismatch);
        assert_eq!(
            raised(),
            [false, true, false, false, false, false, false, false, false],
            "a later report raises it again"
        );
        inputs.clear_estop();
        assert_eq!(raised(), [false; 9]);
        assert_eq!(
            WorkFault::SteerCheckFailed.code().spec().grade,
            probe_robot::AlarmGrade::Critical
        );
        for fault in [
            WorkFault::LiftShort,
            WorkFault::LoadMismatch,
            WorkFault::HaltedInDock,
            WorkFault::LegUndrivable,
            WorkFault::LegMissed,
            WorkFault::LegDeviated,
            WorkFault::ChargeContactorNotOpen,
            WorkFault::HaltedInDoor,
        ] {
            assert_eq!(
                fault.code().spec().grade,
                probe_robot::AlarmGrade::Emergency
            );
        }
        assert_eq!(
            WorkFault::of_leg(probe_robot::LegFault::Kinematics),
            WorkFault::LegUndrivable
        );
        assert_eq!(
            WorkFault::of_leg(probe_robot::LegFault::NoTurn),
            WorkFault::LegUndrivable
        );
        assert_eq!(
            WorkFault::of_leg(probe_robot::LegFault::Curve),
            WorkFault::LegUndrivable
        );
        assert_eq!(
            WorkFault::of_leg(probe_robot::LegFault::Missed),
            WorkFault::LegMissed
        );
        for strayed in [
            probe_robot::LegFault::Deviated,
            probe_robot::LegFault::Aside,
        ] {
            assert_eq!(WorkFault::of_leg(strayed), WorkFault::LegDeviated);
        }
        assert_eq!(
            WorkFault::ALL.map(WorkFault::code),
            [
                codes::LIFT_HEIGHT_NOT_REACHED,
                codes::TRANSFER_LOAD_MISMATCH,
                codes::PIO_HALTED_IN_DOCK,
                codes::PATH_LEG_UNDRIVABLE,
                codes::PRECISE_LEG_MISSED,
                codes::PATH_DEVIATION,
                codes::CONTACTOR_AUX_FEEDBACK_MISMATCH,
                codes::STEER_CHECK_FAILED,
                codes::PIO_HALTED_IN_DOOR,
            ]
        );
    }

    /// A person's reset ends the transfer fault it was sent after, the payload no longer
    /// counting as moving; one reported since stands.
    #[test]
    fn a_reset_ends_the_transfer_fault_reported_before_it_and_no_later_one() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.store_pio_link(Some(PioLink::Connected));
        let raised = || inputs.standing_now().contains(codes::PIO_TRANSFER_FAULT);
        inputs.set_transferring(true);
        let before = inputs.frontier();
        inputs.report_transfer_fault();

        inputs.clear_estop_through(before);
        assert!(raised(), "sent before the report");
        assert!(inputs.is_transferring());

        inputs.release_estop_through(inputs.frontier());
        assert!(raised(), "a release is no person's reset");

        inputs.clear_estop();
        assert!(!raised());
        assert!(!inputs.is_transferring(), "the person has seen to it");

        inputs.set_transferring(true);
        inputs.clear_estop();
        assert!(inputs.is_transferring(), "a transfer under way goes on");
    }

    /// A reset carried out as the work reports leaves the fault standing exactly when it
    /// does not cover the report, and never takes down one reported after it was sent. The
    /// two threads meet anew each round, as no single order of them shows a torn update.
    #[test]
    fn a_reset_racing_a_transfer_fault_covers_all_of_it_or_none() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        const ROUNDS: usize = 200_000;
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.store_pio_link(Some(PioLink::Connected));
        let raised = || inputs.standing_now().contains(codes::PIO_TRANSFER_FAULT);
        let (given, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let await_round = |turn: &AtomicUsize, round: usize| {
            while turn.load(Ordering::Acquire) < round {
                std::hint::spin_loop();
            }
        };
        let mut torn = 0;
        std::thread::scope(|threads| {
            threads.spawn(|| {
                for round in 1..=ROUNDS {
                    await_round(&given, round);
                    inputs.set_transferring(true);
                    inputs.report_transfer_fault();
                    done.store(round, Ordering::Release);
                }
            });
            // Counted, not asserted here: a panic would leave the other thread waiting.
            for round in 1..=ROUNDS {
                inputs.set_transferring(true);
                inputs.report_transfer_fault();
                let sent = inputs.frontier();
                given.store(round, Ordering::Release);
                if round % 2 == 0 {
                    inputs.clear_estop_through(sent);
                } else {
                    inputs.clear_estop();
                }
                await_round(&done, round);
                let covered = inputs.work_cleared_through.load(Ordering::Acquire);
                let stands = covered < inputs.frontier().work;
                torn += usize::from(raised() != stands || inputs.is_transferring() != stands);
                inputs.set_transferring(false);
                inputs.clear_estop();
            }
        });
        assert_eq!(torn, 0, "of {ROUNDS} rounds");
    }

    /// What the robot's work reports stands in the alarms a state frame and the
    /// next work's admission read from the moment it is reported, not a safety
    /// cycle later: the work may end, and its frame go out, before that cycle.
    #[test]
    fn what_the_work_reports_stands_before_the_safety_loop_runs_again() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.clear_estop();
        assert!(inputs.standing_now().is_empty());

        inputs.report_work_fault(WorkFault::ChargeContactorNotOpen);
        inputs.report_work_fault(WorkFault::SteerCheckFailed);
        inputs.report_stage_timeout(PioRun::Receive, 2);
        inputs.report_payload_absent();
        inputs.set_contactor_open_unconfirmed(true);
        inputs.set_data_store_failed(DataStore::DockMarker, true);
        inputs.store_pio_link(Some(PioLink::Connected));
        inputs.set_transferring(true);
        assert!(
            !inputs.standing_now().contains(codes::PIO_TRANSFER_FAULT),
            "a payload moving on a connected link is no fault"
        );
        inputs.report_transfer_fault();
        let standing = inputs.standing_now();
        for code in [
            codes::CONTACTOR_AUX_FEEDBACK_MISMATCH,
            codes::STEER_CHECK_FAILED,
            entry_code(run_slot(PioRun::Receive) * PIO_STAGES + 2),
            codes::PAYLOAD_ABSENT_AT_PORT,
            codes::CONTACTOR_OPEN_UNCONFIRMED,
            codes::ROBOT_DATA_STORE_FAILED,
            codes::PIO_TRANSFER_FAULT,
        ] {
            assert!(
                standing.contains(code),
                "{code:?} not standing: {standing:?}"
            );
        }

        inputs.settle_at_entry_node();
        assert!(
            inputs
                .standing_now()
                .contains(codes::PAYLOAD_ABSENT_AT_PORT),
            "one the robot settled stands until the safety loop has raised it once"
        );

        inputs.set_transferring(false);
        inputs.set_contactor_open_unconfirmed(false);
        inputs.set_data_store_failed(DataStore::DockMarker, false);
        inputs.clear_estop();
        assert!(
            inputs.standing_now().is_empty(),
            "a reset and the work's own word take them down as the safety loop would: {:?}",
            inputs.standing_now()
        );
    }

    #[test]
    fn a_stage_timeout_stands_until_the_robot_settles_it_off_the_dock_or_a_person_resets() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_entry_reports(&mut raw);
            raw.iter().collect::<Vec<_>>()
        };
        assert!(raised().is_empty());

        inputs.report_stage_timeout(PioRun::Deliver, 3);
        assert_eq!(raised(), [codes::PIO_TIMEOUT_DELIVER_03]);
        assert_eq!(
            raised(),
            [codes::PIO_TIMEOUT_DELIVER_03],
            "it stands with nothing more said"
        );
        inputs.settle_at_entry_node();
        assert!(raised().is_empty(), "settled off the dock");

        // Settled before the safety loop looked: it still stands for one cycle.
        inputs.report_stage_timeout(PioRun::Charge, 0);
        inputs.settle_at_entry_node();
        assert_eq!(raised(), [codes::PIO_TIMEOUT_CHARGE_00]);
        assert!(raised().is_empty());

        // In the dock nothing settles it: a person resets.
        inputs.report_stage_timeout(PioRun::Receive, 15);
        inputs.report_stage_timeout(PioRun::Receive, 40);
        assert_eq!(
            raised(),
            [codes::PIO_TIMEOUT_RECEIVE_15],
            "a step past the last counts as the last"
        );
        inputs.clear_estop();
        assert!(raised().is_empty());

        // A settling counts only what was reported before it.
        inputs.settle_at_entry_node();
        inputs.report_stage_timeout(PioRun::Receive, 1);
        assert_eq!(raised(), [codes::PIO_TIMEOUT_RECEIVE_01]);
        assert_eq!(raised(), [codes::PIO_TIMEOUT_RECEIVE_01]);
    }

    /// The equipment's pause stands as a caution for as long as the handshake says
    /// it lasts.
    #[test]
    fn an_equipment_pause_stands_while_it_lasts() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_equipment_paused(&mut raw);
            raw.contains(codes::EQUIPMENT_PAUSED)
        };
        assert_eq!(
            codes::EQUIPMENT_PAUSED.spec().grade,
            probe_robot::AlarmGrade::Caution
        );
        assert!(!raised());
        inputs.set_equipment_paused(true);
        assert!(raised());
        assert!(raised(), "it stands with nothing more said");
        inputs.set_equipment_paused(false);
        assert!(!raised());
    }

    /// A door the robot passes through showing itself not open pauses the robot for
    /// as long as the door pass says it lasts.
    #[test]
    fn a_door_not_open_on_the_pass_stands_while_it_lasts() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_work_flags(&mut raw);
            raw.contains(codes::DOOR_NOT_OPEN_ON_PASS)
        };
        assert_eq!(
            codes::DOOR_NOT_OPEN_ON_PASS.spec().grade,
            probe_robot::AlarmGrade::Danger
        );
        assert!(!raised());
        inputs.set_door_not_open(true);
        assert!(raised());
        inputs.set_door_not_open(false);
        assert!(!raised());
    }

    /// A charger left live stands as a danger for as long as the charge says, short
    /// of a full stop: the verdict it brings keeps the charge contactor closed, as
    /// the charge asks, for opening it would break the circuit under power. See
    /// ADR-108.
    #[test]
    fn a_charger_left_live_stands_short_of_a_full_stop_and_keeps_the_contactor_closed() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_work_flags(&mut raw);
            raw.contains(codes::CHARGER_OUTPUT_NOT_OFF)
        };
        let grade = codes::CHARGER_OUTPUT_NOT_OFF.spec().grade;
        assert_eq!(grade, probe_robot::AlarmGrade::Danger);
        assert!(!raised());
        inputs.want_charge(true);
        inputs.set_charger_live(true);
        assert!(raised());
        inputs.decide_full_stop(
            brake_binding::engage_demanded(Some(grade), false),
            inputs.estop_clears(),
        );
        assert!(
            inputs.charge_close_wanted(),
            "the alarm cut the charge it stands for"
        );
        inputs.set_charger_live(false);
        assert!(!raised());
    }

    /// A contactor the check after a charge could not see open stands as a warning
    /// until a later check sees it open.
    #[test]
    fn an_unconfirmed_charge_contactor_stands_until_a_later_check_sees_it_open() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_contactor_open_unconfirmed(&mut raw);
            raw.contains(codes::CONTACTOR_OPEN_UNCONFIRMED)
        };
        assert_eq!(
            codes::CONTACTOR_OPEN_UNCONFIRMED.spec().grade,
            probe_robot::AlarmGrade::Warning
        );
        assert!(!raised());
        inputs.set_contactor_open_unconfirmed(true);
        assert!(raised());
        assert!(raised(), "it stands with nothing more said");
        inputs.set_contactor_open_unconfirmed(false);
        assert!(!raised());
    }

    /// A steering check that could not be done or finished stands as a warning
    /// until a later check passes; a reset leaves it.
    #[test]
    fn an_unconfirmed_steering_check_stands_until_a_later_one_passes() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_work_flags(&mut raw);
            raw.contains(codes::STEER_CHECK_UNCONFIRMED)
        };
        assert_eq!(
            codes::STEER_CHECK_UNCONFIRMED.spec().grade,
            probe_robot::AlarmGrade::Warning
        );
        assert!(!raised());
        inputs.set_steer_check_unconfirmed(true);
        inputs.clear_estop();
        assert!(raised(), "a reset leaves it");
        inputs.set_steer_check_unconfirmed(false);
        assert!(!raised());
    }

    /// A pick that found no payload at the port raises its warning, which the robot
    /// settles by standing at the entry node again, as it does a stage timeout.
    #[test]
    fn no_payload_at_the_port_stands_until_the_robot_is_back_at_the_entry_node() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = || {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_entry_reports(&mut raw);
            raw.iter().collect::<Vec<_>>()
        };
        assert_eq!(
            codes::PAYLOAD_ABSENT_AT_PORT.spec().grade,
            probe_robot::AlarmGrade::Warning
        );

        inputs.report_payload_absent();
        assert_eq!(raised(), [codes::PAYLOAD_ABSENT_AT_PORT]);
        assert_eq!(raised(), [codes::PAYLOAD_ABSENT_AT_PORT]);
        inputs.settle_at_entry_node();
        assert!(raised().is_empty(), "back at the entry node");

        // Found from the entry node, it settles at once and still stands a cycle.
        inputs.report_payload_absent();
        inputs.settle_at_entry_node();
        assert_eq!(raised(), [codes::PAYLOAD_ABSENT_AT_PORT]);
        assert!(raised().is_empty());

        inputs.report_payload_absent();
        inputs.clear_estop();
        assert!(raised().is_empty(), "or a person resets");
    }

    #[test]
    fn a_reset_sent_before_a_work_fault_leaves_it_standing_however_late_it_lands() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let raised = |fault: WorkFault| {
            let mut raw = ActiveAlarms::NONE;
            inputs.raise_work_faults(&mut raw);
            raw.contains(fault.code())
        };
        let queued = inputs.frontier(); // a person's reset, sent and not yet carried out
        inputs.report_work_fault(WorkFault::LiftShort);
        inputs.clear_estop_through(queued);
        assert!(
            raised(WorkFault::LiftShort),
            "the reset was sent before the fault"
        );

        let after = inputs.frontier();
        inputs.report_work_fault(WorkFault::LoadMismatch);
        inputs.clear_estop_through(after);
        assert!(
            !raised(WorkFault::LiftShort),
            "a reset sent after it lowers it"
        );
        assert!(
            raised(WorkFault::LoadMismatch),
            "a fault reported since stands"
        );

        inputs.clear_estop_through(queued); // a stale reset moves nothing back
        assert!(raised(WorkFault::LoadMismatch));
        inputs.clear_estop();
        assert!(!raised(WorkFault::LoadMismatch));
    }

    #[test]
    fn a_verdict_made_before_a_device_was_registered_does_not_pass_it() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.record_boot(BootVerdict::Passed, 0);
        assert_eq!(inputs.boot_verdict(), BootVerdict::Passed);
        assert!(inputs.watch_device(indicator()));
        assert_eq!(inputs.boot_verdict(), BootVerdict::Pending);
        inputs.record_boot(BootVerdict::Failed, 0);
        assert_eq!(inputs.boot_verdict(), BootVerdict::Failed);
    }

    #[test]
    fn safety_inputs_battery() {
        let (inp, mut feeds) = SafetyInputs::new(1.0);
        assert!((inp.battery() - 1.0).abs() < 1e-9);
        feeds.set_battery(0.5);
        assert!((inp.battery() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn safety_inputs_set_battery_clamps_out_of_range() {
        let (inp, mut feeds) = SafetyInputs::new(1.0);
        feeds.set_battery(1.5);
        assert!((inp.battery() - 1.0).abs() < 1e-9);
        feeds.set_battery(-0.1);
        assert!(inp.battery().abs() < 1e-9);
    }

    #[test]
    fn safety_inputs_set_battery_preserves_nan() {
        let (inp, mut feeds) = SafetyInputs::new(1.0);
        feeds.set_battery(f64::NAN);
        assert!(inp.battery().is_nan());
    }

    #[test]
    fn safety_inputs_snapshot_roundtrip() {
        let (inp, mut feeds) = SafetyInputs::new(1.0);
        let battery = BatteryStatus {
            preferred_soc: 0.42,
            max_cell_temp_c: 38.0,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        feeds.set_battery_status(battery);
        assert_eq!(inp.battery_status(), battery);

        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        feeds.set_contactor_status(bank);
        assert_eq!(inp.contactor_status(), bank);
    }

    #[test]
    fn safety_inputs_estop() {
        let (inp, _feeds) = SafetyInputs::new(1.0);
        assert!(!inp.is_estop_requested());
        inp.request_estop();
        assert!(inp.is_estop_requested());
        inp.clear_estop();
        assert!(!inp.is_estop_requested());
    }

    #[test]
    fn a_clear_takes_back_only_the_requests_its_sender_saw() {
        let (inp, _feeds) = SafetyInputs::new(1.0);
        inp.request_estop();
        let seen = inp.frontier();
        inp.request_estop(); // a new stop after the clear was sent
        inp.clear_estop_through(seen);
        assert!(inp.is_estop_requested(), "the newer stop survives");
        inp.clear_estop_through(inp.frontier());
        assert!(!inp.is_estop_requested());
        inp.clear_estop_through(seen); // a stale clear arriving late moves nothing back
        assert!(!inp.is_estop_requested());
    }

    #[test]
    fn spawn_and_shutdown() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());

        // Let it run a few cycles
        wait_for_ticks(&handle, 5);

        // Should have heartbeats
        assert!(handle.heartbeat.count() > 0);

        // Normal state
        assert_eq!(handle.safety_grade(), None);
        // Envelope is the nominal cap from PowerEnvelope: SoC=1.0,
        // temp=25 °C puts the derate table at factor 1.0, so the
        // velocity factor is 1.0 and the acceleration caps are finite
        // (no DCL reported → table fallback at nominal accel).
        let env = handle.motion_envelope();
        assert!((env.velocity_factor - 1.0).abs() < 1e-9);
        assert!(env.max_linear_accel.is_finite() && env.max_linear_accel > 0.0);
        assert!(env.max_angular_accel.is_finite() && env.max_angular_accel > 0.0);
        // No demand — healthy pack, no progress fault.
        assert_eq!(handle.health_demand(), HealthDemand::NONE);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn detects_low_battery() {
        let shutdown = ShutdownSignal::new();
        let mut handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let mut feeds = handle.take_feeds().expect("feeds");

        // Set battery to emergency level
        feeds.set_battery(0.03);

        // Wait for safety thread to detect
        wait_for_ticks(&handle, 5);

        assert_eq!(
            handle.safety_grade(),
            Some(probe_robot::AlarmGrade::Emergency)
        );
        // Low SoC also drives charge demand.
        assert_eq!(handle.health_demand().charge, ChargeDemand::Danger);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn detects_estop() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());

        handle.inputs.request_estop();
        wait_for_ticks(&handle, 5);

        assert_eq!(
            handle.safety_grade(),
            Some(probe_robot::AlarmGrade::Emergency)
        );

        handle.inputs.clear_estop();
        wait_for_ticks(&handle, 5);

        assert_eq!(handle.safety_grade(), None);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn contactor_snapshot_drives_emergency_interlock() {
        // Regression guard for the snapshot plumbing: publishing a
        // contactor bank with the charge contactor closed must flow
        // through to the monitor and raise Emergency without any
        // scalar-battery coupling.
        let shutdown = ShutdownSignal::new();
        let mut handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let mut feeds = handle.take_feeds().expect("feeds");

        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        feeds.set_contactor_status(bank);
        wait_for_ticks(&handle, 5);

        assert_eq!(
            handle.safety_grade(),
            Some(probe_robot::AlarmGrade::Emergency)
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_robot_held_at_a_charger_stands_still_without_an_alarm_until_let_go() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let cycles = || wait_for_ticks(&handle, 5);
        cycles();
        let free = handle.motion_envelope();
        assert_ne!(free, MotionEnvelope::FULL_STOP);

        handle.inputs.hold_at_charger(true);
        cycles();
        assert_eq!(handle.motion_envelope(), MotionEnvelope::FULL_STOP);
        assert_eq!(handle.safety_grade(), None, "held is no fault");

        handle.inputs.hold_at_charger(false);
        cycles();
        assert_eq!(handle.motion_envelope(), free);
        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_charge_contactor_the_sequence_holds_stops_the_robot_without_an_alarm() {
        use probe_robot::alarm::codes;

        let shutdown = ShutdownSignal::new();
        let mut handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let mut feeds = handle.take_feeds().expect("feeds");
        let closed = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        let cycles = || wait_for_ticks(&handle, 5);

        handle.inputs.want_charge(true);
        cycles();
        assert_eq!(
            handle.motion_envelope(),
            MotionEnvelope::FULL_STOP,
            "held still"
        );
        feeds.set_contactor_status(closed);
        cycles();
        assert_eq!(handle.safety_grade(), None, "a charge is no fault");
        assert_eq!(handle.motion_envelope(), MotionEnvelope::FULL_STOP);

        // Let go while the contacts still part: no alarm within the grace.
        handle.inputs.want_charge(false);
        cycles();
        assert_eq!(handle.safety_grade(), None);
        assert_eq!(
            handle.motion_envelope(),
            MotionEnvelope::FULL_STOP,
            "still coupled"
        );
        // Still conducting past it: the contactor did not open.
        std::thread::sleep(std::time::Duration::from_millis(CHARGE_RELEASE_GRACE_MS));
        cycles();
        assert!(
            handle
                .health_snapshot()
                .alarms
                .contains(codes::INTERLOCK_CHARGE_CONTACTOR_CONDUCTING)
        );

        feeds.set_contactor_status(ContactorBankStatus::UNKNOWN);
        handle.inputs.clear_estop();
        cycles();
        assert!(
            handle.motion_envelope().velocity_factor > 0.0,
            "uncoupled, the robot may move"
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn the_snapshot_carries_every_raised_alarm_and_the_one_behind_the_grade() {
        use probe_robot::alarm::codes;

        let shutdown = ShutdownSignal::new();
        let config = SafetyThreadConfig {
            alarm_table: probe_robot::AlarmTable::catalog().with_grade(
                codes::BATTERY_SOC_WARNING,
                probe_robot::AlarmGrade::Critical,
            ),
            ..SafetyThreadConfig::default()
        };
        let mut handle = spawn(config, shutdown.clone());
        let mut feeds = handle.take_feeds().expect("feeds");

        feeds.set_battery(0.12); // BATTERY_SOC_WARNING, Critical for this model
        handle.inputs().request_estop(); // ESTOP_REQUESTED, Emergency
        wait_for_ticks(&handle, 5);

        let snapshot = handle.health_snapshot();
        assert!(snapshot.alarms.contains(codes::BATTERY_SOC_WARNING));
        assert!(snapshot.alarms.contains(codes::ESTOP_REQUESTED));
        assert_eq!(snapshot.grade, Some(probe_robot::AlarmGrade::Critical));
        assert_eq!(snapshot.representative, Some(codes::BATTERY_SOC_WARNING));

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn hot_battery_drives_thermal_monitor_demand() {
        let shutdown = ShutdownSignal::new();
        let mut handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let mut feeds = handle.take_feeds().expect("feeds");

        let battery = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 47.0, // Monitor band (45..=50)
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        feeds.set_battery_status(battery);
        wait_for_ticks(&handle, 5);

        assert_eq!(handle.safety_grade(), None);
        assert_eq!(handle.health_demand().thermal, ThermalDemand::Monitor);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn the_models_temperature_limits_reach_the_alarm_the_derate_and_the_demand() {
        use probe_robot::alarm::codes;

        // The same temperatures under the defaults and under limits raised by five degrees.
        let raised = BatteryTemperatureLimits::new(55.0, 60.0, 65.0, -20.0).expect("in order");
        for (limits, code, factor, at_48) in [
            (
                BatteryTemperatureLimits::DEFAULT,
                codes::BATTERY_TEMP_DANGER,
                0.2,
                ThermalDemand::Monitor,
            ),
            (
                raised,
                codes::BATTERY_TEMP_WARNING,
                0.5,
                ThermalDemand::None,
            ),
        ] {
            let shutdown = ShutdownSignal::new();
            let config = SafetyThreadConfig {
                battery_temperature: limits,
                ..SafetyThreadConfig::default()
            };
            let mut handle = spawn(config, shutdown.clone());
            let mut feeds = handle.take_feeds().expect("feeds");
            let mut feed = |temp: f32| {
                feeds.set_battery_status(BatteryStatus {
                    preferred_soc: 0.8,
                    max_cell_temp_c: temp,
                    ..BatteryStatus::UNKNOWN
                });
                wait_for_ticks(&handle, 5);
            };

            feed(57.0);
            let snapshot = handle.health_snapshot();
            assert_eq!(snapshot.representative, Some(code), "{limits:?}");
            let slowed = handle.motion_envelope().velocity_factor;
            assert!((slowed - factor).abs() < 1e-6, "{limits:?}: {slowed}");
            assert_eq!(handle.health_demand().thermal, ThermalDemand::Isolate);

            feed(48.0);
            assert_eq!(handle.health_demand().thermal, at_48, "{limits:?}");

            shutdown.trigger();
            handle.join().unwrap();
        }
    }

    /// An idle brake stub, as its device thread would hold it.
    fn idle_brake() -> probe_device::brake::StubBrake {
        use probe_device::brake::{BrakeCapability, BrakeId, StubBrake};
        let ids = [BrakeId::Parking];
        let mut stub = StubBrake::new("brake_main", BrakeCapability::empty(), ids.to_vec(), 50.0);
        stub.try_set_telemetry(StubBrake::idle_frame(BrakeCapability::empty(), &ids, 0))
            .unwrap();
        stub
    }

    #[test]
    fn an_estop_holds_the_brake_through_its_device_cycle() {
        use probe_device::brake::{BrakeId, BrakePort, RequestableBrakeState};
        let mut brake_device = brake_binding::BrakeDevice::default();

        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        // The test thread plays the brake's device thread.
        let mut brake = idle_brake();
        let device = ShutdownSignal::new();

        // No E-Stop, healthy pack: the brake follows motion control.
        handle.inputs.want_brake_released(true);
        wait_for_ticks(&handle, 2);
        brake_device.cycle(&mut brake, &handle.inputs, &device);
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Released),
        );

        // Two fresh cycles past the request: one already in flight may have sampled
        // the flag before it.
        handle.inputs.request_estop();
        wait_for_ticks(&handle, 2);
        brake_device.cycle(&mut brake, &handle.inputs, &device);
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
        );

        shutdown.trigger();
        let inputs = handle.inputs.clone();
        handle.join().unwrap();
        assert!(
            !inputs.run_permitted(),
            "the loop leaves the brake held when it stops"
        );
    }

    /// The safety loop keeps what it has standing to be read as often as a reader
    /// likes, apart from what it raised since the last take; the control loop's own
    /// stand beside them.
    #[test]
    fn each_loops_standing_alarms_are_read_again_until_they_are_down() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let inputs = &handle.inputs;
        let until = |what: &str, wanted: &dyn Fn(&ActiveAlarms) -> bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !wanted(&inputs.standing_now()) {
                assert!(std::time::Instant::now() < deadline, "{what}");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        let danger = codes::HOST_MEMORY_DANGER;

        inputs.set_host_memory(Some(AlarmGrade::Danger));
        until("raised", &|a| a.contains(danger));
        let _ = inputs.take_raised_since();
        assert!(inputs.standing_now().contains(danger), "not taken");
        inputs.set_host_memory(None);
        until("down with the loop", &|a| !a.contains(danger));

        let mut own = ActiveAlarms::NONE;
        own.raise(codes::LOCALIZATION_LOST);
        inputs.note_raised(&own);
        assert!(inputs.standing_now().contains(codes::LOCALIZATION_LOST));
        inputs.note_raised(&ActiveAlarms::NONE);
        assert!(!inputs.standing_now().contains(codes::LOCALIZATION_LOST));

        shutdown.trigger();
        handle.join().unwrap();
    }

    /// An alarm that stands on past a take is not raised since it: each loop adds
    /// an alarm as it rises, and one that rises again after it went down.
    #[test]
    fn an_alarm_standing_on_past_a_take_is_not_raised_since_it() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let inputs = &handle.inputs;
        let until = |what: &str, wanted: &dyn Fn(&ActiveAlarms) -> bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !wanted(&inputs.standing_now()) {
                assert!(std::time::Instant::now() < deadline, "{what}");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        let danger = codes::HOST_MEMORY_DANGER;

        inputs.set_host_memory(Some(AlarmGrade::Danger));
        until("raised", &|a| a.contains(danger));
        assert!(inputs.take_raised_since().contains(danger), "risen");
        // Cycles go by with it standing.
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!inputs.take_raised_since().contains(danger), "stood on");
        inputs.set_host_memory(None);
        until("down", &|a| !a.contains(danger));
        inputs.set_host_memory(Some(AlarmGrade::Danger));
        until("raised again", &|a| a.contains(danger));
        assert!(inputs.take_raised_since().contains(danger), "risen again");

        let mut own = ActiveAlarms::NONE;
        own.raise(codes::LOCALIZATION_LOST);
        inputs.note_raised(&own);
        assert!(
            inputs
                .take_raised_since()
                .contains(codes::LOCALIZATION_LOST)
        );
        inputs.note_raised(&own);
        assert!(
            !inputs
                .take_raised_since()
                .contains(codes::LOCALIZATION_LOST),
            "the control loop's own stood on"
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn a_brake_that_did_not_engage_grades_critical_and_stays_held() {
        use probe_device::brake::{
            BrakeId, BrakePort, BrakeProtectionFlags, RequestableBrakeState,
        };
        let mut brake_device = brake_binding::BrakeDevice::default();

        let shutdown = ShutdownSignal::new();
        // Healthy pack, no E-Stop: the only alarm source is the brake.
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let mut brake = idle_brake();
        brake
            .inject_fault(BrakeProtectionFlags::ENGAGE_TIMEOUT)
            .unwrap();
        let device = ShutdownSignal::new();

        brake_device.cycle(&mut brake, &handle.inputs, &device);
        wait_for_ticks(&handle, 2);
        assert_eq!(handle.safety_grade(), Some(AlarmGrade::Critical));
        assert!(!handle.inputs.run_permitted());
        brake_device.cycle(&mut brake, &handle.inputs, &device);
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
            "a Critical brake fault keeps the hold demanded"
        );

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn thermal_runaway_flag_raises_critical_and_evacuate() {
        let shutdown = ShutdownSignal::new();
        let mut handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        let mut feeds = handle.take_feeds().expect("feeds");

        let battery = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 25.0,
            protection_flags: BmsProtectionFlags::THERMAL_RUNAWAY,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        feeds.set_battery_status(battery);
        wait_for_ticks(&handle, 5);

        assert_eq!(handle.safety_grade(), Some(AlarmGrade::Critical));
        assert_eq!(handle.health_demand().thermal, ThermalDemand::Evacuate);

        shutdown.trigger();
        handle.join().unwrap();
    }

    /// A software switch that read "no device" just before a device was fitted and read
    /// cannot overwrite what the device read.
    #[test]
    fn a_device_fitted_during_a_software_switch_wins() {
        use std::sync::{Arc, Barrier};
        for device_reads in [Some(SwitchPosition::Manual), None] {
            let (inputs, _feeds) = SafetyInputs::new(1.0);
            let inputs = Arc::new(inputs);
            let checked = Arc::new(Barrier::new(2));
            let resume = Arc::new(Barrier::new(2));
            let software = {
                let (inputs, checked, resume) = (inputs.clone(), checked.clone(), resume.clone());
                std::thread::spawn(move || {
                    let mut first = true;
                    inputs.set_software_switch_between(SwitchPosition::Automatic, || {
                        if std::mem::take(&mut first) {
                            checked.wait();
                            resume.wait();
                        }
                    })
                })
            };
            checked.wait();
            assert!(inputs.fit_switch());
            if device_reads.is_some() {
                inputs.store_switch(device_reads);
            }
            resume.wait();
            assert!(!software.join().unwrap(), "the software switch is refused");
            let expected = device_reads.map_or(RobotModeState::Unknown, |p| {
                RobotModeState::from_switch(Some(p))
            });
            assert_eq!(inputs.operating_mode(), expected, "the fitted switch wins");
        }
    }

    #[test]
    fn the_software_switch_turns_a_robot_without_a_device_and_a_second_device_is_refused() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        assert_eq!(inputs.operating_mode(), RobotModeState::Automatic);
        assert!(inputs.set_software_switch(SwitchPosition::Manual));
        assert_eq!(inputs.operating_mode(), RobotModeState::Manual);

        assert!(inputs.fit_switch());
        assert_eq!(inputs.operating_mode(), RobotModeState::Unknown);
        inputs.store_switch(Some(SwitchPosition::Maintenance));
        assert!(!inputs.fit_switch(), "one device only");
        assert_eq!(
            inputs.operating_mode(),
            RobotModeState::Maintenance,
            "a refused second device leaves the first one's reading"
        );
        assert!(!inputs.set_software_switch(SwitchPosition::Automatic));
        assert_eq!(inputs.operating_mode(), RobotModeState::Maintenance);
    }

    /// The start-up check's steps as one check at `now_ms` leaves them.
    fn steps_at(
        watch: &mut DeviceWatch,
        inputs: &SafetyInputs,
        now_ms: u64,
        (main, fields): (Option<ContactorState>, ProtectiveFieldStatus),
    ) -> SelfCheck {
        let mut raw = ActiveAlarms::NONE;
        watch.check(inputs, now_ms, (main, fields), &mut raw);
        watch.self_check(inputs, now_ms)
    }

    fn step_of(check: SelfCheck, item: CheckItem) -> CheckStep {
        *check.step(item).expect("the check has the step")
    }

    fn device(name: &str, heartbeat: &Heartbeat, first_answer_ms: u64) -> WatchedDevice {
        WatchedDevice {
            name: name.into(),
            code: codes::INDICATOR_COMM_LOSS,
            heartbeat: heartbeat.clone(),
            stale_ms: 1_000,
            first_answer_ms,
            rail: PowerRail::Control,
            first_report: None,
        }
    }

    const NOTHING: (Option<ContactorState>, ProtectiveFieldStatus) =
        (None, ProtectiveFieldStatus::UNKNOWN);

    #[test]
    fn the_first_answers_name_the_devices_waited_for_and_run_against_the_nearest_time() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let (scanner, bms) = (Heartbeat::new(), Heartbeat::new());
        assert!(inputs.watch_device(device("scanner", &scanner, 10_000)));
        assert!(inputs.watch_device(device("bms", &bms, 5_000)));
        let mut watch = DeviceWatch::new();
        let answers = |watch: &mut DeviceWatch, now| {
            step_of(
                steps_at(watch, &inputs, now, NOTHING),
                CheckItem::DevicesAnswer,
            )
        };

        let step = answers(&mut watch, 0);
        assert_eq!(step.state, StepState::Running);
        assert_eq!(step.waiting_for, DeviceSet::NONE.with(0).with(1));
        assert_eq!(
            (step.elapsed_ms, step.limit_ms),
            (Some(0), Some(5_000)),
            "the BMS is nearest its time"
        );

        bms.beat();
        let step = answers(&mut watch, 4_000);
        assert_eq!(
            step.waiting_for,
            DeviceSet::NONE.with(0),
            "the BMS answered"
        );
        assert_eq!(
            (step.elapsed_ms, step.limit_ms),
            (Some(4_000), Some(10_000))
        );
        assert_eq!(inputs.watched_name(0), Some("scanner"));
        assert_eq!(inputs.watched_name(2), None);

        let step = answers(&mut watch, 10_001);
        assert_eq!(step.state, StepState::Failed);
        assert_eq!(step.code, Some(codes::DEVICE_NO_ANSWER_AT_BOOT));
        assert_eq!(
            step.waiting_for,
            DeviceSet::NONE.with(0),
            "the device that never answered"
        );

        scanner.beat();
        assert_eq!(
            answers(&mut watch, 11_000).state,
            StepState::Failed,
            "a late answer does not clear it"
        );

        let (inputs, scanner) = watched(PowerRail::Control, 5_000);
        let mut watch = DeviceWatch::new();
        scanner.beat();
        assert_eq!(
            step_of(
                steps_at(&mut watch, &inputs, 0, NOTHING),
                CheckItem::DevicesAnswer
            ),
            CheckStep::new(CheckItem::DevicesAnswer, StepState::Passed)
        );
    }

    #[test]
    fn a_device_waiting_for_its_power_is_waited_for_without_a_time_until_its_power_is_up() {
        let (inputs, _heartbeat) = watched(PowerRail::MainContactor, 5_000);
        let mut watch = DeviceWatch::new();
        let step = step_of(
            steps_at(&mut watch, &inputs, 1_000, NOTHING),
            CheckItem::DevicesAnswer,
        );
        assert_eq!(step.state, StepState::Running);
        assert_eq!(step.waiting_for, DeviceSet::NONE.with(0));
        assert_eq!((step.elapsed_ms, step.limit_ms), (None, None));

        let closed = (Some(ContactorState::Closed), ProtectiveFieldStatus::UNKNOWN);
        steps_at(&mut watch, &inputs, 3_000, closed);
        let step = step_of(
            steps_at(&mut watch, &inputs, 4_000, closed),
            CheckItem::DevicesAnswer,
        );
        assert_eq!((step.elapsed_ms, step.limit_ms), (Some(1_000), Some(5_000)));
    }

    #[test]
    fn start_up_lists_only_the_steps_the_model_runs_in_the_order_it_runs_them() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let mut watch = DeviceWatch::new();
        assert!(
            steps_at(&mut watch, &inputs, 0, NOTHING).steps().is_empty(),
            "nothing watched, nothing tested"
        );

        let (inputs, fields) = release_scene(|inputs, _, _| {
            inputs.check_brake_hold();
            assert!(inputs.fit_self_test(60_000, FirstReport::default()));
            inputs.fit_contactor();
            inputs.note_main_contactor(true);
            inputs.test_main_open();
        });
        let heartbeat = Heartbeat::new();
        assert!(inputs.watch_device(device("indicator", &heartbeat, 60_000)));
        let mut watch = DeviceWatch::new();
        let check = steps_at(&mut watch, &inputs, 0, (None, fields));
        let items: Vec<_> = check.steps().iter().map(|step| step.item).collect();
        assert_eq!(
            items,
            [
                CheckItem::DevicesAnswer,
                CheckItem::SafetySelfTest,
                CheckItem::MainContactorOpen,
                CheckItem::BrakeHold,
                CheckItem::BrakeReleaseTest,
            ]
        );
        assert!(
            !check.finished,
            "the control loop says when start-up is over"
        );
    }

    #[test]
    fn the_main_contactor_step_waits_for_a_report_and_runs_while_the_cut_is_asked() {
        let at = |state| (Some(state), ProtectiveFieldStatus::UNKNOWN);
        let inputs = testing_the_main_contactor();
        let main = |watch: &mut DeviceWatch, now, seen| {
            step_of(
                steps_at(watch, &inputs, now, seen),
                CheckItem::MainContactorOpen,
            )
        };
        let mut watch = DeviceWatch::new();
        assert_eq!(main(&mut watch, 0, NOTHING).state, StepState::Waiting);
        let step = main(&mut watch, 100, at(ContactorState::Closed));
        assert_eq!(step.state, StepState::Running);
        assert_eq!((step.elapsed_ms, step.limit_ms), (Some(0), Some(2_000)));
        let step = main(&mut watch, 600, at(ContactorState::Opening));
        assert_eq!(step.elapsed_ms, Some(500));
        assert_eq!(
            main(&mut watch, 700, at(ContactorState::Open)),
            CheckStep::new(CheckItem::MainContactorOpen, StepState::Passed)
        );

        let mut watch = DeviceWatch::new();
        main(&mut watch, 0, at(ContactorState::Closed));
        let step = main(
            &mut watch,
            MAIN_OPEN_TEST_MS + 1,
            at(ContactorState::Closed),
        );
        assert_eq!(step.state, StepState::Failed);
        assert_eq!(step.code, Some(codes::CONTACTOR_WELD_DETECTED));
    }

    /// A device that tests itself, answered: `report` is its self test as one field frame.
    fn testing_itself(limit_ms: u64) -> (SafetyInputs, FirstReport) {
        let (inputs, heartbeat) = watched(PowerRail::Control, 60_000);
        heartbeat.beat();
        let answered = FirstReport::default();
        assert!(inputs.fit_self_test(limit_ms, answered.clone()));
        assert!(
            !inputs.fit_self_test(limit_ms, FirstReport::default()),
            "one protective-stop device"
        );
        (inputs, answered)
    }

    fn report(self_test: SelfTest) -> ProtectiveFieldStatus {
        ProtectiveFieldStatus {
            self_test,
            ..ProtectiveFieldStatus::UNKNOWN
        }
    }

    /// Start-up waits for the result of a device that tests itself: not timed before
    /// the device's first answer, then against its time, and it passes once the
    /// device reports a pass.
    #[test]
    fn a_device_that_tests_itself_holds_start_up_until_its_result() {
        let (inputs, answered) = testing_itself(5_000);
        let mut watch = DeviceWatch::new();
        let mut at = |now, result| {
            let seen = look_at(&mut watch, &inputs, now, report(result));
            (
                seen,
                step_of(watch.self_check(&inputs, now), CheckItem::SafetySelfTest),
            )
        };

        let ((verdict, raw), step) = at(0, SelfTest::NotReported);
        assert_eq!(verdict, BootVerdict::Pending, "waits for the result");
        assert!(raw.is_empty(), "{raw:?}");
        assert_eq!(step.state, StepState::Waiting, "before the first answer");

        answered.mark();
        at(100, SelfTest::NotReported);
        let ((verdict, _), step) = at(3_100, SelfTest::NotReported);
        assert_eq!(verdict, BootVerdict::Pending);
        assert_eq!(step.state, StepState::Running);
        assert_eq!((step.elapsed_ms, step.limit_ms), (Some(3_000), Some(5_000)));

        let ((verdict, raw), step) = at(4_000, SelfTest::Passed);
        assert_eq!(verdict, BootVerdict::Passed);
        assert!(!raw.contains(codes::SAFETY_SELF_TEST_NO_RESULT));
        assert_eq!(step.state, StepState::Passed);
        assert_eq!(
            at(4_100, SelfTest::NotReported).0.0,
            BootVerdict::Passed,
            "a pass stands"
        );
    }

    /// No result within the device's time fails start-up for good with its own code;
    /// a later pass does not clear it.
    #[test]
    fn a_self_test_without_a_result_in_its_time_fails_start_up_for_good() {
        let (inputs, answered) = testing_itself(5_000);
        answered.mark();
        let mut watch = DeviceWatch::new();
        look_at(&mut watch, &inputs, 0, report(SelfTest::NotReported));
        let (verdict, _) = look_at(&mut watch, &inputs, 5_000, report(SelfTest::NotReported));
        assert_eq!(verdict, BootVerdict::Pending, "within its time");

        let (verdict, raw) = look_at(&mut watch, &inputs, 5_001, report(SelfTest::NotReported));
        assert_eq!(verdict, BootVerdict::Failed);
        assert!(raw.contains(codes::SAFETY_SELF_TEST_NO_RESULT));
        assert!(!raw.contains(codes::DEVICE_NO_ANSWER_AT_BOOT), "it answers");
        let step = step_of(watch.self_check(&inputs, 5_001), CheckItem::SafetySelfTest);
        assert_eq!(step.state, StepState::Failed);
        assert_eq!(step.code, Some(codes::SAFETY_SELF_TEST_NO_RESULT));

        let (verdict, raw) = look_at(&mut watch, &inputs, 6_000, report(SelfTest::Passed));
        assert_eq!(
            verdict,
            BootVerdict::Failed,
            "a late pass does not clear it"
        );
        assert!(raw.contains(codes::SAFETY_SELF_TEST_NO_RESULT));
    }

    /// A report of failure fails start-up for good, from a device that tests itself
    /// or not, and its step names it; a device that does not test itself has no step
    /// and holds nothing.
    #[test]
    fn a_failed_self_test_shows_and_stands_and_a_device_without_one_has_no_step() {
        let (inputs, heartbeat) = watched(PowerRail::Control, 5_000);
        heartbeat.beat();
        let mut watch = DeviceWatch::new();
        assert_eq!(
            look_at(&mut watch, &inputs, 0, report(SelfTest::NotReported)).0,
            BootVerdict::Passed,
            "a device that does not test itself holds nothing"
        );
        assert!(
            watch
                .self_check(&inputs, 0)
                .step(CheckItem::SafetySelfTest)
                .is_none()
        );

        let (inputs, _answered) = testing_itself(5_000);
        let mut watch = DeviceWatch::new();
        look_at(&mut watch, &inputs, 0, report(SelfTest::Failed));
        let (verdict, raw) = look_at(&mut watch, &inputs, 100, report(SelfTest::Passed));
        assert_eq!(
            verdict,
            BootVerdict::Failed,
            "a later pass does not clear it"
        );
        assert!(raw.contains(codes::SAFETY_SELF_TEST_FAILED));
        let step = step_of(watch.self_check(&inputs, 100), CheckItem::SafetySelfTest);
        assert_eq!(step.state, StepState::Failed);
        assert_eq!(step.code, Some(codes::SAFETY_SELF_TEST_FAILED));
    }

    #[test]
    fn the_brake_hold_step_runs_until_the_switches_report_the_brakes_held() {
        let hold = |inputs: &SafetyInputs| {
            let mut watch = DeviceWatch::new();
            step_of(
                steps_at(&mut watch, inputs, 0, NOTHING),
                CheckItem::BrakeHold,
            )
        };
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        inputs.fit_brake();
        inputs.check_brake_hold();
        assert_eq!(hold(&inputs).state, StepState::Running);
        inputs.store_brake_held(true);
        assert_eq!(hold(&inputs).state, StepState::Passed);

        inputs.store_brake_held(false);
        inputs.store_brake_fault(BrakeFault::EngageTimeout);
        let step = hold(&inputs);
        assert_eq!(step.state, StepState::Failed);
        assert_eq!(step.code, Some(codes::BRAKE_ENGAGE_TIMEOUT));
    }

    #[test]
    fn the_release_test_step_waits_runs_each_move_against_its_time_and_passes() {
        let (inputs, fields) = release_scene(|_, _, _| {});
        let mut test = ReleaseTest::default();
        let mut at = |verdict, now| {
            let mut raw = ActiveAlarms::NONE;
            test.judge(verdict, &inputs, fields, now, &mut raw);
            test.step(&inputs, now).expect("the model runs the test")
        };
        assert_eq!(at(BootVerdict::Pending, 0).state, StepState::Waiting);
        let step = at(BootVerdict::Passed, 10);
        assert_eq!(step.state, StepState::Running, "releasing");
        assert_eq!((step.elapsed_ms, step.limit_ms), (Some(0), Some(5_000)));
        release(&inputs);
        at(BootVerdict::Passed, 20);
        inputs.store_brakes_released(false);
        let step = at(BootVerdict::Passed, 120);
        assert_eq!(step.state, StepState::Running, "engaging");
        assert_eq!(step.elapsed_ms, Some(100));
        inputs.store_brake_held(true);
        assert_eq!(
            at(BootVerdict::Passed, 130),
            CheckStep::new(CheckItem::BrakeReleaseTest, StepState::Passed)
        );
    }

    #[test]
    fn the_release_test_step_waits_for_its_conditions_and_an_unconfirmed_one_passes_once_seen() {
        let (inputs, fields) = release_scene(|inputs, _, _| {
            inputs.store_imu_tilt(Some(3.0_f64.to_radians()));
        });
        let mut test = ReleaseTest::default();
        let mut at = |now| {
            let mut raw = ActiveAlarms::NONE;
            test.judge(BootVerdict::Passed, &inputs, fields, now, &mut raw);
            test.step(&inputs, now).expect("the model runs the test")
        };
        at(0);
        let step = at(1_000);
        assert_eq!(
            step.state,
            StepState::Running,
            "waits for the robot to stand level"
        );
        assert_eq!((step.elapsed_ms, step.limit_ms), (Some(1_000), Some(5_000)));
        let step = at(RELEASE_TEST_READ_MS + 1);
        assert_eq!(step.state, StepState::Unconfirmed);
        assert_eq!(step.code, Some(codes::BRAKE_REENGAGE_UNCONFIRMED));

        release(&inputs);
        at(RELEASE_TEST_READ_MS + 10);
        inputs.store_brakes_released(false);
        inputs.store_brake_held(true);
        assert_eq!(at(RELEASE_TEST_READ_MS + 20).state, StepState::Passed);
    }

    #[test]
    fn a_model_without_a_test_has_no_step_for_it() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        assert!(ReleaseTest::default().step(&inputs, 0).is_none());
        assert!(MainOpenCheck::default().step(&inputs, 0).is_none());
        assert!(BrakeHoldCheck::default().step(&inputs).is_none());
    }
}
