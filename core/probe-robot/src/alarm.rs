//! Robot alarm catalog and the active-alarm bitmap (ADR-079).
//!
//! A source only raises or clears its alarm's bit. What the alarm does follows from its
//! grade, read from an [`AlarmTable`] built once at start-up (catalog defaults plus model
//! overrides). The set is a fixed-size bitmap: raising an alarm that is already raised
//! changes nothing however often a sensor repeats it, and a scan costs the catalog's size,
//! not the rate at which sources fire.

use std::fmt;

use crate::types::AlarmGrade;

/// Bits in [`ActiveAlarms`]: the catalog's room to grow, but for the last, which marks
/// a long block ([`ActiveAlarms::blocked_long`]).
pub const ALARM_CAPACITY: usize = 512;
const WORDS: usize = ALARM_CAPACITY / 64;
/// The bit of the last word that marks a long block.
const BLOCKED_LONG: u64 = 1 << 63;

/// A catalog alarm. Its number is its bit in [`ActiveAlarms`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AlarmCode(u16);

impl AlarmCode {
    /// The bit this code owns.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The catalog entry.
    #[must_use]
    pub fn spec(self) -> &'static AlarmSpec {
        &CATALOG[self.index()]
    }

    /// The stable name reported upward — the code as the fleet sees it.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    /// The code with this stable name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        CATALOG.iter().find(|s| s.name == name).map(|s| s.code)
    }
}

impl fmt::Debug for AlarmCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The closed classification the fleet imposes on every robot's alarms (ADR-079 D5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlarmCategory {
    Power,
    Drive,
    SafetySensor,
    Communication,
    Localization,
    Payload,
    System,
    Other,
}

/// One catalog entry.
#[derive(Debug)]
pub struct AlarmSpec {
    pub code: AlarmCode,
    /// Stable name, never reused once released (ADR-079 D7).
    pub name: &'static str,
    pub category: AlarmCategory,
    /// Default grade; a model may override it ([`AlarmTable::with_grade`]).
    pub grade: AlarmGrade,
    /// How long the source must hold the alarm before it counts.
    pub debounce_ms: u32,
    /// What shows its cause is gone. The catalog cannot take a code without it.
    pub clears: Clears,
}

/// What shows an alarm's cause is gone (ADR-079 Amendment 10): something the robot
/// observes, never a time that runs out. A one-off happening the robot cannot see
/// end is no alarm but an event on the timeline.
///
/// Whether the alarm also waits for a person once its cause is gone is its grade's
/// to say (ADR-079 D4): a latching grade holds it for a reset, or a restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clears {
    /// The reading or input that raises it reads normal again.
    Source,
    /// What the robot sees in its normal running, as written: what clears a warning
    /// that something is not yet confirmed, or the cause of a step that failed.
    Observed(&'static str),
    /// Nothing the robot reads can tell the cause was dealt with, such as a payload
    /// lost on a transfer or a check that failed: a person sees to it and resets.
    Reset,
    /// Never raised: the code stays only so its name is never reused (ADR-079 D7).
    Retired,
}

/// How a pausing alarm brings the robot to rest (ADR-079 Amendment 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StopMode {
    /// The usual deceleration ramp: the load stays put and the path is kept.
    #[default]
    Decelerate,
    /// Zero speed at once. For a source whose stopping distance is part of its safety
    /// sizing, such as a software protective field drawn for a stop at full braking.
    Immediate,
}

/// What the raised pausing alarms ask of the robot this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pause {
    /// `Immediate` when any raised pausing alarm asks for it.
    pub mode: StopMode,
    /// How long every pausing alarm must stay clear before the robot moves on: the
    /// longest hold among the raised ones.
    pub resume_hold_ms: u32,
}

/// Resume hold for a pausing alarm a model leaves at the default.
pub const DEFAULT_RESUME_HOLD_MS: u32 = 3_000;

/// The catalog's stop mode: immediate for a protective field, whose length is drawn
/// for a stop at full braking.
fn default_stop_mode(code: AlarmCode) -> StopMode {
    if code == codes::SAFETY_FIELD_SW_PROTECTIVE {
        StopMode::Immediate
    } else {
        StopMode::Decelerate
    }
}

/// Codes that pause the robot by what they are, whatever grade they carry: the grade
/// says how soon a person has to look, and a protective field stops the robot before
/// anybody does. No grade a model or a fleet gives one takes the pause from it. See
/// ADR-079.
const PAUSES: ActiveAlarms = ActiveAlarms::of(&[codes::SAFETY_FIELD_SW_PROTECTIVE]);

/// The warning-field codes, nearest first: bit `i` of a protective-stop device's
/// warning fields raises entry `i`, and fields past the last raise the last.
pub const WARNING_FIELDS: [AlarmCode; 4] = [
    codes::SAFETY_FIELD_WARNING_1,
    codes::SAFETY_FIELD_WARNING_2,
    codes::SAFETY_FIELD_WARNING_3,
    codes::SAFETY_FIELD_WARNING_4,
];

/// The alarms a robot's battery raises: its charge's bands, its temperature's and
/// its BMS's protection flags. The speed their grade leaves the robot is reported
/// as the battery's, any other alarm's as its alarm grade's. A drive code that
/// names the battery, such as a speed held by its regen, is not among them: its
/// grade is the robot's, not the pack's. See ADR-099.
pub const BATTERY_ALARMS: ActiveAlarms = ActiveAlarms::of(&[
    codes::BATTERY_SOC_CAUTION,
    codes::BATTERY_SOC_WARNING,
    codes::BATTERY_SOC_DANGER,
    codes::BATTERY_SOC_EMERGENCY,
    codes::BATTERY_SOC_INVALID,
    codes::BATTERY_TEMP_WARNING,
    codes::BATTERY_TEMP_DANGER,
    codes::BATTERY_TEMP_HIGH_EMERGENCY,
    codes::BATTERY_TEMP_LOW_EMERGENCY,
    codes::BATTERY_TEMP_INVALID,
    codes::BMS_THERMAL_RUNAWAY,
    codes::BMS_INTERNAL_FAULT,
    codes::BMS_SHORT_CIRCUIT_DISCHARGE,
    codes::BMS_CELL_OVERVOLTAGE,
    codes::BMS_CELL_UNDERVOLTAGE,
    codes::BMS_CELL_OVERTEMP_CHARGE,
    codes::BMS_CELL_OVERTEMP_DISCHARGE,
    codes::BMS_CELL_UNDERTEMP_CHARGE,
    codes::BMS_CELL_UNDERTEMP_DISCHARGE,
    codes::BMS_DISCHARGE_OVERCURRENT,
    codes::BMS_PACK_OVERVOLTAGE,
    codes::BMS_PACK_UNDERVOLTAGE,
    codes::BMS_CELL_OV_WARNING,
    codes::BMS_CELL_UV_WARNING,
    codes::BMS_CHARGE_OVERCURRENT,
    codes::BMS_CELL_IMBALANCE,
    codes::BMS_COMMUNICATION_LOST,
    codes::BMS_NO_REPORT_AT_BOOT,
    codes::BMS_CALIBRATION_INVALID,
    codes::BMS_SENSOR_FAULT,
    codes::BMS_CHARGE_OVERCURRENT_WARNING,
    codes::BMS_CELL_IMBALANCE_WARNING,
]);

macro_rules! catalog {
    ($(
        $(#[$doc:meta])*
        $name:ident = $grade:ident, $category:ident, $clears:ident $(($evidence:literal))?;
    )*) => {
        /// Catalog codes, numbered in declaration order. Append only: a released code
        /// keeps its number and meaning (ADR-079 D7).
        pub mod codes {
            use super::AlarmCode;

            /// Numbers the codes in declaration order, without the macro recursion
            /// a counter would need for a catalog this long.
            #[expect(non_camel_case_types, reason = "named after the codes")]
            #[repr(u16)]
            enum Number {
                $( $name, )*
            }

            $(
                $(#[$doc])*
                pub const $name: AlarmCode = AlarmCode(Number::$name as u16);
            )*
        }

        /// Every alarm, indexed by [`AlarmCode::index`].
        pub static CATALOG: &[AlarmSpec] = &[
            $( AlarmSpec {
                code: codes::$name,
                name: stringify!($name),
                category: AlarmCategory::$category,
                grade: AlarmGrade::$grade,
                debounce_ms: 0,
                clears: Clears::$clears $(($evidence))?,
            }, )*
        ];
    };
}

catalog! {
    /// `SoC` in the caution band.
    BATTERY_SOC_CAUTION = Caution, Power, Source;
    /// `SoC` in the warning band.
    BATTERY_SOC_WARNING = Warning, Power, Source;
    /// `SoC` in the danger band.
    BATTERY_SOC_DANGER = Danger, Power, Source;
    /// `SoC` below the emergency threshold.
    BATTERY_SOC_EMERGENCY = Emergency, Power, Source;
    /// `SoC` reading is NaN or infinite.
    BATTERY_SOC_INVALID = Emergency, SafetySensor, Source;
    /// Cell temperature in the warning band.
    BATTERY_TEMP_WARNING = Warning, Power, Source;
    /// Cell temperature in the danger band.
    BATTERY_TEMP_DANGER = Danger, Power, Source;
    /// Cell temperature at or above the high emergency threshold.
    BATTERY_TEMP_HIGH_EMERGENCY = Emergency, Power, Source;
    /// Cell temperature at or below the low emergency threshold.
    BATTERY_TEMP_LOW_EMERGENCY = Emergency, Power, Source;
    /// Temperature reading is NaN or infinite.
    BATTERY_TEMP_INVALID = Emergency, SafetySensor, Source;
    BMS_THERMAL_RUNAWAY = Critical, Power, Source;
    BMS_INTERNAL_FAULT = Critical, Power, Source;
    BMS_SHORT_CIRCUIT_DISCHARGE = Critical, Power, Source;
    BMS_CELL_OVERVOLTAGE = Emergency, Power, Source;
    BMS_CELL_UNDERVOLTAGE = Emergency, Power, Source;
    BMS_CELL_OVERTEMP_CHARGE = Emergency, Power, Source;
    BMS_CELL_OVERTEMP_DISCHARGE = Emergency, Power, Source;
    BMS_CELL_UNDERTEMP_CHARGE = Emergency, Power, Source;
    BMS_CELL_UNDERTEMP_DISCHARGE = Emergency, Power, Source;
    BMS_DISCHARGE_OVERCURRENT = Emergency, Power, Source;
    BMS_PACK_OVERVOLTAGE = Emergency, Power, Source;
    BMS_PACK_UNDERVOLTAGE = Emergency, Power, Source;
    /// Warnings slow the robot; the matching trips stop it until a person resets it.
    BMS_CELL_OV_WARNING = Warning, Power, Source;
    BMS_CELL_UV_WARNING = Warning, Power, Source;
    /// The charge-overcurrent trip.
    BMS_CHARGE_OVERCURRENT = Emergency, Power, Source;
    /// The cell-imbalance trip.
    BMS_CELL_IMBALANCE = Emergency, Power, Source;
    /// Stale BMS data is assumed worst-case.
    BMS_COMMUNICATION_LOST = Danger, Communication, Source;
    BMS_CALIBRATION_INVALID = Warning, Power, Source;
    /// The BMS flags a cell voltage or temperature sensor disconnected or shorted. An
    /// emergency stop, as a temperature reading that is missing or NaN is
    /// (`BATTERY_TEMP_INVALID`): one fault, whichever way the driver shows it, and the
    /// BMS's own protection is as blind as the robot. See ADR-005.
    BMS_SENSOR_FAULT = Emergency, SafetySensor, Source;
    /// Raised by the bank flag or by any contactor reporting welded.
    CONTACTOR_WELD_DETECTED = Critical, Power, Source;
    /// Raised by the bank's debounced flag, or by the check after a charge finding
    /// the charge contactor not open with its auxiliary contact agreeing: that one
    /// stands until a person resets, and the robot stays on the charger. See
    /// ADR-090.
    CONTACTOR_AUX_FEEDBACK_MISMATCH = Emergency, Power, Reset;
    CONTACTOR_PRECHARGE_TIMEOUT = Emergency, Power, Source;
    CONTACTOR_PRECHARGE_VOLTAGE_LOW = Emergency, Power, Source;
    CONTACTOR_COMMAND_TIMEOUT = Emergency, Power, Source;
    CONTACTOR_CONTROLLER_FIRMWARE_FAULT = Emergency, Power, Source;
    CONTACTOR_COIL_OPEN_CIRCUIT = Danger, Power, Source;
    CONTACTOR_COIL_OVER_TEMPERATURE = Danger, Power, Source;
    CONTACTOR_COIL_OVERCURRENT = Danger, Power, Source;
    CONTACTOR_CONTROLLER_COMM_LOSS = Danger, Communication, Source;
    CONTACTOR_CONTROLLER_SUPPLY_LOW = Danger, Power, Source;
    CONTACTOR_CONTROLLER_SUPPLY_HIGH = Danger, Power, Source;
    /// The charge contactor conducts: no motion while coupled to a charger.
    INTERLOCK_CHARGE_CONTACTOR_CONDUCTING = Emergency, Power, Source;
    /// The contactor bank or a protective-stop device reports its wired E-Stop input asserted.
    /// Standing at Emergency, the fleet reads it by this name as the robot's emergency
    /// stop and stops every robot (ADR-054).
    INTERLOCK_ESTOP_INPUT = Emergency, SafetySensor, Source;
    /// The battery is in a charge-state transient that does not permit motion.
    INTERLOCK_BATTERY_STATE = Emergency, Power, Source;
    /// A software E-Stop was requested and not yet cleared. Standing at Emergency, the
    /// fleet reads it by this name as the robot's emergency stop and stops every robot
    /// (ADR-054).
    ESTOP_REQUESTED = Emergency, SafetySensor, Source;
    /// The runtime latched an emergency stop (an E-Stop or an Emergency alarm) and waits
    /// for a person's reset.
    STOP_LATCHED = Emergency, System, Reset;
    /// A Critical alarm or a reported hardware fault latched a fault. A reset does not
    /// clear it; only a restart does.
    CRITICAL_FAULT = Critical, System, Reset;
    /// `SoC` failed to rise while charging.
    CHARGE_SOC_STAGNANT = Warning, Power, Source;
    /// No charge current flowed while charging.
    CHARGE_NO_CURRENT = Warning, Power, Source;
    /// The charger's output has not read off within the time given for it after
    /// the robot asked it off, or the robot cannot hear it: the charge contactor
    /// stays closed, as opening it under power would arc, and the robot stands at
    /// the charger, keeping its work, until the output reads off. An emergency
    /// stop still opens it. See ADR-108.
    CHARGER_OUTPUT_NOT_OFF = Danger, Power, Source;
    /// A brake told to engage did not.
    BRAKE_ENGAGE_TIMEOUT = Critical, Drive, Source;
    /// A brake reports a fault but still holds.
    BRAKE_FAULT = Danger, Drive, Source;
    /// The safety loop panicked: motion is capped at a full stop and the process shuts
    /// down. Nothing is left to act on a person's reset, so only a restart clears it.
    SAFETY_LOOP_STOPPED = Critical, System, Reset;
    /// The pose estimate is degraded. The control loop holds speed to 40 % of the command
    /// (ADR-011) and this grade's own reduction applies on top.
    LOCALIZATION_DEGRADED = Caution, Localization, Source;
    /// The pose estimate was lost after the robot had found its pose; it pauses until
    /// the estimate comes back (ADR-011).
    LOCALIZATION_LOST = Danger, Localization, Source;
    /// The search for the first pose ran past its timeout; the robot stays in start-up
    /// and the alarm clears once the pose is found (ADR-011).
    LOCALIZATION_INIT_TIMEOUT = Danger, Localization, Source;
    /// Charge current approaching its limit, before the trip.
    BMS_CHARGE_OVERCURRENT_WARNING = Warning, Power, Source;
    /// Cell voltage spread approaching the imbalance threshold, before the trip.
    BMS_CELL_IMBALANCE_WARNING = Warning, Power, Source;
    /// A safety scanner reports its hardware protective field breached: its outputs
    /// cut the drive, and a person resets it.
    SAFETY_FIELD_HW_PROTECTIVE = Emergency, SafetySensor, Source;
    /// A safety scanner reports its software protective field breached: the robot stops
    /// at once and moves on when the field has stayed clear. Stopping is the field's own,
    /// whatever the grade: a warning, as people and robots cross its way all day, that
    /// rises to a danger once the robot has got no farther for long. See ADR-079.
    SAFETY_FIELD_SW_PROTECTIVE = Warning, SafetySensor, Source;
    /// Warning field 1, the nearest; each warning field slows the robot by its own factor.
    SAFETY_FIELD_WARNING_1 = Warning, SafetySensor, Source;
    SAFETY_FIELD_WARNING_2 = Warning, SafetySensor, Source;
    SAFETY_FIELD_WARNING_3 = Warning, SafetySensor, Source;
    /// Warning field 4, and any field beyond it.
    SAFETY_FIELD_WARNING_4 = Warning, SafetySensor, Source;
    /// The safety scanner has not confirmed the field set the robot selected; the
    /// fields it watches may be shorter than the speed needs.
    SAFETY_FIELD_SET_UNCONFIRMED = Danger, SafetySensor, Source;
    /// Stale safety-scanner data: its fields are unknown.
    SAFETY_SCANNER_COMM_LOSS = Danger, Communication, Source;
    /// The robot is faster than the confirmed field set's top speed: its fields may be too
    /// short to stop in. Raised by the robot's own check.
    SAFETY_FIELD_OVERSPEED = Emergency, SafetySensor, Source;
    /// The safety controller's speed monitoring cut the drive: the robot was faster than
    /// the active field set allows.
    SAFETY_SPEED_MONITOR_TRIP = Emergency, SafetySensor, Source;
    /// Stale operating-switch data: the mode a person selected is unknown.
    OPERATING_SWITCH_COMM_LOSS = Danger, Communication, Source;
    /// Stale brake-controller data: whether the brakes hold, and whether a hold demanded
    /// reached them, is unknown.
    BRAKE_CONTROLLER_COMM_LOSS = Danger, Communication, Source;
    /// The main contactor does not conduct: the drive has no power. The PLC closes it
    /// when a person presses the reset button. Not latched, so it clears once the
    /// contactor closes; the cause of a cut latches instead. See ADR-079.
    CONTACTOR_MAIN_OPEN = Danger, Power, Source;
    /// Stale indicator data: the robot cannot give the start warning, so it does not
    /// start.
    INDICATOR_COMM_LOSS = Danger, Communication, Source;
    /// Never raised: each stage has its own timeout code, `PIO_TIMEOUT_RECEIVE_00` and
    /// on. The code stays so its name is never reused. See ADR-085 and ADR-079.
    PIO_TIMEOUT = Warning, Payload, Retired;
    /// The payload was moving when the handshake failed: a step timed out, the
    /// equipment raised its error, or the PIO link dropped. An emergency stop that a
    /// person resets. See ADR-085.
    PIO_TRANSFER_FAULT = Emergency, Payload, Reset;
    /// Stale PIO-module data: no handshake can run. While a payload moves, the transfer
    /// fault rises with it.
    PIO_DEVICE_COMM_LOSS = Warning, Communication, Source;
    /// The host runs short of memory, as the agent reads it: memory in use, swap in use
    /// or memory pressure past its Caution threshold. The drive server grades the
    /// agent's reading and the safety loop raises one of these three at a time; each
    /// slows or pauses the robot by its grade, as any alarm does.
    HOST_MEMORY_CAUTION = Caution, System, Source;
    /// See [`HOST_MEMORY_CAUTION`]: past the Warning thresholds.
    HOST_MEMORY_WARNING = Warning, System, Source;
    /// See [`HOST_MEMORY_CAUTION`]: past the Danger thresholds.
    HOST_MEMORY_DANGER = Danger, System, Source;
    /// The agent reported the host's memory once and then fell quiet: how short the
    /// host runs is no longer known. A `HOST_MEMORY_*` grade that stood stays, as
    /// silence does not show the host recovered. The agent may have died or stalled
    /// for want of memory itself.
    HOST_MEMORY_UNREPORTED = Caution, System, Observed("a reading from the agent arrives again");
    /// A device never answered within its first-answer time after the robot started:
    /// wiring, power or the device itself, for a person to look at. A late answer does
    /// not clear it, nor does a reset; a restart runs the start-up check again. A
    /// device that answered once and then fell silent raises its own communication
    /// code instead. See ADR-090.
    DEVICE_NO_ANSWER_AT_BOOT = Critical, Communication, Reset;
    /// `DEVICE_NO_ANSWER_AT_BOOT` for the battery's BMS: it gave no telemetry within
    /// its first-answer time after the robot started, so nobody knows how charged the
    /// robot is. Named apart so a person goes to the battery. See ADR-090.
    BMS_NO_REPORT_AT_BOOT = Critical, Power, Reset;
    /// The robot cannot keep what it must on its own disk: its lifetime counters or
    /// the mark that it stands docked. That means trouble with the host's disk or file
    /// system, so the robot slows for a person to look, and goes on working. It clears
    /// once a write succeeds again. See ADR-091.
    ROBOT_DATA_STORE_FAILED = Warning, System, Observed("a write to the robot's store succeeds again");
    /// Stale system panel data: a person at the robot cannot reset it.
    SYSTEM_PANEL_COMM_LOSS = Danger, Communication, Source;
    /// The lift stood short of the height the robot works a port at as it reached
    /// the contact node, or stopped short of the height it works to on the
    /// transfer: a lift sensor out of true or a sagging lift, which trying
    /// again would most likely repeat. The robot stops where it stands, drive and
    /// lift, for a person to lower the lift and inspect it; the handshake ends there
    /// without backing out. An emergency stop, not Critical: the person's reset
    /// after that clears it, with no restart or start-up check. See ADR-094.
    LIFT_HEIGHT_NOT_REACHED = Emergency, Payload, Reset;
    /// After a transfer without signals, the payload sensor on the fork says
    /// otherwise than the upstream: a pick left the fork empty, or a drop left the
    /// payload on it. Where the payload is is not known, so the robot stops where
    /// it stands for a person to find it. The same holds for a robot told to leave a
    /// dock where its payload may hang, no sensor and nobody saying where it is: a
    /// person sees to the payload, and says where it is or drives the robot out to the
    /// entry node by hand. An emergency stop, not Critical: the equipment may be at
    /// fault rather than the robot, and the person's reset clears it, with no restart
    /// or start-up check. See ADR-085.
    TRANSFER_LOAD_MISMATCH = Emergency, Payload, Reset;
    /// A payload sensor is silent: the robot cannot tell, ahead of a transfer without
    /// signals, whether the port holds a payload.
    PAYLOAD_SENSOR_COMM_LOSS = Warning, Communication, Source;
    /// The reader of payload identifiers is silent: the robot goes on carrying, but
    /// reports each payload it takes on as not read. See ADR-115.
    IDENTIFIER_READER_COMM_LOSS = Caution, Communication, Source;
    /// The IMU is silent: the robot cannot tell how it stands, and its localization
    /// goes on without it. What reads the IMU treats silence as not knowing.
    IMU_COMM_LOSS = Warning, Communication, Source;
    /// A stage of a pick outlasted its time: the cause, standing beside whatever
    /// alarm stops the robot where it stood. The number is the stage a handshake
    /// failure reports, `_00` to `_15`. It clears once the robot has dropped every
    /// PIO line at the entry node, or on a reset. See ADR-085.
    PIO_TIMEOUT_RECEIVE_00 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_01 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_02 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_03 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_04 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_05 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_06 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_07 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_08 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_09 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_10 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_11 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_12 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_13 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_14 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_RECEIVE_15 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    /// A stage of a drop outlasted its time: the cause, standing beside whatever
    /// alarm stops the robot where it stood. The number is the stage a handshake
    /// failure reports, `_00` to `_15`. It clears once the robot has dropped every
    /// PIO line at the entry node, or on a reset. See ADR-085.
    PIO_TIMEOUT_DELIVER_00 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_01 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_02 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_03 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_04 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_05 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_06 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_07 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_08 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_09 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_10 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_11 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_12 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_13 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_14 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_DELIVER_15 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    /// A stage of a charge outlasted its time: the cause, standing beside whatever
    /// alarm stops the robot where it stood. The number is the stage a handshake
    /// failure reports, `_00` to `_15`. It clears once the robot has dropped every
    /// PIO line at the entry node, or on a reset. See ADR-085.
    PIO_TIMEOUT_CHARGE_00 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_01 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_02 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_03 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_04 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_05 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_06 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_07 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_08 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_09 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_10 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_11 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_12 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_13 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_14 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    PIO_TIMEOUT_CHARGE_15 = Warning, Payload, Observed("the robot has dropped every PIO line at the entry node");
    /// A step timed out and the handshake ended with the robot still in the dock,
    /// its PIO lines perhaps as they were: the equipment may hold its light curtain
    /// muted for it. An emergency stop that a person resets once they have seen to
    /// the robot and the equipment. See ADR-085.
    PIO_HALTED_IN_DOCK = Emergency, Payload, Reset;
    /// The robot cannot drive a leg of its path: its kinematics cannot keep the
    /// heading the leg asks for, or it starts off heading wrong where it may not
    /// turn. An emergency stop that a person resets. See ADR-085.
    PATH_LEG_UNDRIVABLE = Emergency, Drive, Reset;
    /// The robot stopped at the end of a precise leg with its heading out of the
    /// leg's tolerance. An emergency stop that a person resets. See ADR-085.
    PRECISE_LEG_MISSED = Emergency, Drive, Reset;
    /// The robot strayed from its path while driving: farther from the line, or
    /// heading further off it, than the model allows. An emergency stop that a
    /// person resets. See ADR-085.
    PATH_DEVIATION = Emergency, Drive, Reset;
    /// A pick at equipment that trades no signals found no payload at the port, by
    /// the robot's own sensors before it drove in or before it lifted: the payload
    /// the order named is not there. The order fails; the alarm clears once the
    /// robot stands at the entry node again, or on a reset. See ADR-085.
    PAYLOAD_ABSENT_AT_PORT = Warning, Payload, Observed("the robot stands at the entry node again");
    /// The equipment pauses the stage of the handshake under way, which stops the
    /// stage's clock. It clears as the pause ends; a pause that lasts past its limit
    /// times the stage out with that stage's own alarm. See ADR-085.
    EQUIPMENT_PAUSED = Caution, Payload, Source;
    /// The start-up brake release test did not run, or did not see the brakes
    /// release: on a slope, with a payload on, with something in the safety fields,
    /// where the robot may stand docked, or with what tells any of that unread. That
    /// the brakes engage again is not yet seen. Work goes on unless the model refuses
    /// it until tested. It clears once the robot has released its brakes and their
    /// release switches report them engaged again, as the first drive away and stop
    /// does; an engage that does not come is `BRAKE_ENGAGE_TIMEOUT`. See ADR-090 and
    /// ADR-079.
    BRAKE_REENGAGE_UNCONFIRMED = Warning, Drive, Observed("the brakes release and their switches report them engaged again, as the first drive away and stop does");
    /// A protective-stop device (a safety scanner, or the safety controller in front
    /// of several) reports its own self test failed: the robot cannot trust it to
    /// stop it. A later pass does not clear it, nor does a reset; a restart reads the
    /// device again. One that reports no result in its time raises
    /// `SAFETY_SELF_TEST_NO_RESULT` instead. See ADR-090.
    SAFETY_SELF_TEST_FAILED = Critical, SafetySensor, Reset;
    /// The check after a charge could not see the charge contactor open: its
    /// auxiliary contact said nothing within the check's time, or the contactor bank
    /// fell silent. Nothing is known to be wrong, and work goes on. It clears once a later check sees the contactor
    /// open. See ADR-090.
    CONTACTOR_OPEN_UNCONFIRMED = Warning, Power, Observed("a later check after a charge sees the charge contactor open");
    /// A protective-stop device that tests itself answers but reported no result
    /// within its self-test time after its first answer: the robot cannot tell the
    /// device will stop it. Its communication works, so the wiring is not to blame. A
    /// late pass does not clear it, nor does a reset; a restart runs the start-up
    /// check again. See ADR-090.
    SAFETY_SELF_TEST_NO_RESULT = Critical, SafetySensor, Reset;
    /// The battery takes back too little current for the robot to slow down as gently
    /// as its warning fields were drawn for, and the speed those fields still slow it
    /// from has fallen into the nearest field's creep band while it drives: it moves on,
    /// too slowly to work. It clears once the battery takes back enough again. A drive code, not a
    /// power one: a full pack takes back least, and a power code would end its charge.
    /// See ADR-099.
    SPEED_HELD_BY_BATTERY_REGEN = Warning, Drive, Source;
    /// What the robot carries lets it slow down too gently for its warning fields,
    /// and the speed those fields still slow it from has fallen into the nearest
    /// field's creep band while it drives: it moves on, too slowly to work. A payload
    /// the robot cannot identify drives by the strictest it may carry, which no screen
    /// shows beforehand. It clears once the limits it drives by rise again. Which
    /// payload set them is in the robot's drive limits. See ADR-099.
    SPEED_HELD_BY_PAYLOAD = Warning, Drive, Source;
    /// The check of the steering after a charge found a steering wheel turning the
    /// other way, settling off the angle asked, too slow or not turning, or a limit
    /// or home switch reading otherwise than where its cam is: the robot stays on
    /// the charger until a person has seen to it and resets. Which wheel and what
    /// it read is in the robot's log. See ADR-090.
    STEER_CHECK_FAILED = Critical, Drive, Reset;
    /// The check of the steering after a charge could not be done or finished: the
    /// robot was stopped, paused or taken out of automatic, or its drive reports no
    /// switches its model fits. Nothing is known to be wrong, and work goes on. A
    /// reset does not clear it; a later check that passes does. See ADR-090.
    STEER_CHECK_UNCONFIRMED = Warning, Drive, Observed("a later check of the steering after a charge passes");
    /// Perception sees a target: something on the robot's path, or anything it reports
    /// at a distance. The robot slows, its indicators warn, and it goes on. Perception
    /// is no safety device, so it only makes the robot more careful and never eases
    /// what a safety scanner decides. It clears once perception reports nothing in
    /// sight; perception that falls silent leaves it as it last read. See ADR-079.
    PERCEPTION_TARGET_DETECTED = Caution, Localization, Source;
    /// Perception has completed no cycle for five of its intervals, and at least a
    /// second: it keeps failing, hangs, or stopped. The robot drives on, slowed, as its
    /// safety scanners still guard it; what perception last read stands meanwhile, so a
    /// target it saw stays raised. See ADR-079.
    PERCEPTION_UNRESPONSIVE = Warning, Localization, Observed("perception completes a cycle again");
    /// A stage of a door pass outlasted its time: the cause, standing beside whatever
    /// alarm stops the robot where it stood. The number is the stage a door failure
    /// reports, `_00` to `_15`. It clears once the robot has dropped every PIO line
    /// in front of the door or past it, or on a reset. See ADR-102.
    PIO_TIMEOUT_DOOR_00 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_01 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_02 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_03 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_04 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_05 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_06 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_07 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_08 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_09 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_10 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_11 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_12 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_13 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_14 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    PIO_TIMEOUT_DOOR_15 = Warning, Payload, Observed("the robot has dropped every PIO line outside the door");
    /// The robot drives through a door that shows itself not open: it pauses where it
    /// stands, its lines held so the door stays as it is, and goes on once the door
    /// shows itself open again. The pass stage's own time still runs. See ADR-102.
    DOOR_NOT_OPEN_ON_PASS = Danger, Payload, Source;
    /// A door pass failed with the robot inside the door, its lines held so the door
    /// does not close on it: the pass outlasted its time or the robot could not drive
    /// it. An emergency stop that a person resets once they have seen to the robot
    /// and the door; the reset drops the lines. See ADR-102.
    PIO_HALTED_IN_DOOR = Emergency, Payload, Reset;
    /// The real-time threads keep running late: in more than one second of the last
    /// few, a thread's tick ran past its period. A safety or control loop that runs
    /// late reacts late, so the robot slows by the grade to make up for it, and goes
    /// on working. One stall of the host on its own is no alarm, only a line in the
    /// robot's log. The threads are read off the real-time path; they do nothing for
    /// it. See ADR-079.
    RT_TICKS_LATE = Caution, System, Observed("the real-time threads keep their periods for a whole window");
    /// The robot has not reached its fleet's broker for a few seconds: what the fleet
    /// sends meanwhile, a cancel, a pause or an emergency stop among it, does not reach
    /// it. The robot drives on no further than the fleet has released it and stands at
    /// the end of that until the link comes back; this alarm is what shows it at the
    /// robot, where the fleet's own alarm for the lost robot is not seen. A short drop
    /// the link rides through, as a roam between access points, raises nothing. See
    /// ADR-110.
    FLEET_LINK_LOST = Caution, Communication, Observed("the robot connects to its fleet's broker again");
    /// The `SoC` rose ahead of the charge that flowed into the pack, or rose with
    /// no charge current at all: the estimate is not to be trusted. The charge
    /// goes on.
    CHARGE_SOC_AHEAD = Warning, Power, Source;
}

const _: () = assert!(CATALOG.len() < ALARM_CAPACITY);

/// The most stages one protocol run walks, each with its own timeout code. The
/// Solution refuses to store a protocol whose run is longer.
pub const PIO_STAGES: usize = 16;

/// What a protocol run does, which names its stage-timeout codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PioRun {
    Receive,
    Deliver,
    Charge,
    /// A pass through a door on the route.
    Door,
}

/// The timeout code of `stage` in a run of `run`, numbered as a handshake failure
/// reports its stage; `None` past [`PIO_STAGES`].
#[must_use]
pub const fn pio_stage_timeout(run: PioRun, stage: usize) -> Option<AlarmCode> {
    if stage >= PIO_STAGES {
        return None;
    }
    let first = match run {
        PioRun::Receive => codes::PIO_TIMEOUT_RECEIVE_00,
        PioRun::Deliver => codes::PIO_TIMEOUT_DELIVER_00,
        PioRun::Charge => codes::PIO_TIMEOUT_CHARGE_00,
        PioRun::Door => codes::PIO_TIMEOUT_DOOR_00,
    };
    // Each run's codes are declared in stage order, one after another.
    #[expect(clippy::cast_possible_truncation, reason = "stage is below PIO_STAGES")]
    let offset = stage as u16;
    Some(AlarmCode(first.0 + offset))
}

// Declared in stage order: the lookup above counts on it.
const _: () = assert!(codes::PIO_TIMEOUT_RECEIVE_15.0 == codes::PIO_TIMEOUT_RECEIVE_00.0 + 15);
const _: () = assert!(codes::PIO_TIMEOUT_DELIVER_00.0 == codes::PIO_TIMEOUT_RECEIVE_15.0 + 1);
const _: () = assert!(codes::PIO_TIMEOUT_DELIVER_15.0 == codes::PIO_TIMEOUT_DELIVER_00.0 + 15);
const _: () = assert!(codes::PIO_TIMEOUT_CHARGE_15.0 == codes::PIO_TIMEOUT_CHARGE_00.0 + 15);
const _: () = assert!(codes::PIO_TIMEOUT_DOOR_15.0 == codes::PIO_TIMEOUT_DOOR_00.0 + 15);

// ── Active set ─────────────────────────────────────────────────────────

/// The raised alarms, one bit per catalog code, and whether the robot is blocked for
/// long. `Copy`, 64 bytes, no allocation.
///
/// The mark of a long block goes wherever the alarms go, so whoever grades them grades
/// `SAFETY_FIELD_SW_PROTECTIVE` alike. It is no alarm: neither listed nor counted as one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ActiveAlarms {
    words: [u64; WORDS],
}

impl ActiveAlarms {
    pub const NONE: Self = Self { words: [0; WORDS] };

    /// The set of `codes`, built at compile time.
    #[must_use]
    pub const fn of(codes: &[AlarmCode]) -> Self {
        let mut words = [0; WORDS];
        let mut i = 0;
        while i < codes.len() {
            let index = codes[i].index();
            words[index / 64] |= 1 << (index % 64);
            i += 1;
        }
        Self { words }
    }

    /// The alarms raised both here and in `other`.
    #[must_use]
    pub fn within(&self, other: &Self) -> Self {
        let mut words = self.words;
        for (w, o) in words.iter_mut().zip(other.words) {
            *w &= o;
        }
        Self { words }
    }

    /// The alarms raised here and not in `other`.
    #[must_use]
    pub fn without(&self, other: &Self) -> Self {
        let mut words = self.words;
        for (w, o) in words.iter_mut().zip(other.words) {
            *w &= !o;
        }
        Self { words }
    }

    pub fn raise(&mut self, code: AlarmCode) {
        self.words[code.index() / 64] |= 1 << (code.index() % 64);
    }

    pub fn set(&mut self, code: AlarmCode, on: bool) {
        if on {
            self.raise(code);
        } else {
            self.words[code.index() / 64] &= !(1 << (code.index() % 64));
        }
    }

    #[must_use]
    pub fn contains(&self, code: AlarmCode) -> bool {
        self.words[code.index() / 64] & (1 << (code.index() % 64)) != 0
    }

    /// Marks the robot as blocked for longer than its alarm stays a warning, or not.
    pub fn set_blocked_long(&mut self, long: bool) {
        self.words[WORDS - 1] &= !BLOCKED_LONG;
        if long {
            self.words[WORDS - 1] |= BLOCKED_LONG;
        }
    }

    /// Whether the robot is blocked for longer than its alarm stays a warning.
    #[must_use]
    pub fn blocked_long(&self) -> bool {
        self.words[WORDS - 1] & BLOCKED_LONG != 0
    }

    /// The words without the mark of a long block.
    fn codes(&self) -> [u64; WORDS] {
        let mut words = self.words;
        words[WORDS - 1] &= !BLOCKED_LONG;
        words
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.codes().iter().all(|w| *w == 0)
    }

    /// Raised codes in catalog order.
    pub fn iter(&self) -> impl Iterator<Item = AlarmCode> + '_ {
        Bits::new(self.codes())
    }

    /// Adds every alarm raised in `other`.
    pub fn union(&mut self, other: &Self) {
        for (w, o) in self.words.iter_mut().zip(other.words) {
            *w |= o;
        }
    }

    /// Codes that differ from `self` in `next`, each with whether it is now raised.
    /// One entry per changed code: an alarm that stays raised yields nothing.
    pub fn changes<'a>(&'a self, next: &'a Self) -> impl Iterator<Item = (AlarmCode, bool)> + 'a {
        let mut diff = [0; WORDS];
        for (d, (a, b)) in diff.iter_mut().zip(self.codes().iter().zip(next.codes())) {
            *d = a ^ b;
        }
        Bits::new(diff).map(|code| (code, next.contains(code)))
    }

    /// Worst grade under the catalog defaults, for callers without a model table.
    #[must_use]
    pub fn worst_by_catalog(&self) -> Option<AlarmGrade> {
        self.iter().map(|code| code.spec().grade).max()
    }
}

/// The alarms raised at any moment since a reader last took them, for a reader that
/// looks less often than the loop raising them: an alarm that stood one cycle
/// between two looks is still seen once. Wait-free on both sides, no allocation.
#[derive(Debug, Default)]
pub struct RaisedSince {
    words: [std::sync::atomic::AtomicU64; WORDS],
}

impl RaisedSince {
    /// Adds every alarm raised in `alarms`.
    pub fn add(&self, alarms: &ActiveAlarms) {
        for (word, raised) in self.words.iter().zip(alarms.words) {
            if raised != 0 {
                word.fetch_or(raised, std::sync::atomic::Ordering::Release);
            }
        }
    }

    /// Every alarm added since the last take, leaving none.
    pub fn take(&self) -> ActiveAlarms {
        ActiveAlarms {
            words: std::array::from_fn(|i| {
                self.words[i].swap(0, std::sync::atomic::Ordering::AcqRel)
            }),
        }
    }
}

/// The alarms a loop has standing as of its last cycle, for a reader on another
/// thread that must not wait for them to come round through other loops. Reading
/// leaves them in place. Wait-free on both sides, no allocation.
///
/// The words are stored one by one, so a load may take some words from one cycle
/// and the rest from the next; an alarm standing in both cycles is read either way.
#[derive(Debug, Default)]
pub struct LatestAlarms {
    words: [std::sync::atomic::AtomicU64; WORDS],
}

impl LatestAlarms {
    /// Replaces the set with `alarms`.
    pub fn store(&self, alarms: &ActiveAlarms) {
        for (word, raised) in self.words.iter().zip(alarms.words) {
            word.store(raised, std::sync::atomic::Ordering::Release);
        }
    }

    /// The set last stored.
    #[must_use]
    pub fn load(&self) -> ActiveAlarms {
        ActiveAlarms {
            words: std::array::from_fn(|i| {
                self.words[i].load(std::sync::atomic::Ordering::Acquire)
            }),
        }
    }
}

impl fmt::Debug for ActiveAlarms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut set = f.debug_set();
        set.entries(self.iter());
        if self.blocked_long() {
            set.entry(&format_args!("blocked long"));
        }
        set.finish()
    }
}

struct Bits {
    words: [u64; WORDS],
    word: usize,
}

impl Bits {
    const fn new(words: [u64; WORDS]) -> Self {
        Self { words, word: 0 }
    }
}

impl Iterator for Bits {
    type Item = AlarmCode;

    fn next(&mut self) -> Option<AlarmCode> {
        while self.word < WORDS {
            let bits = self.words[self.word];
            if bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                self.words[self.word] = bits & (bits - 1);
                // Lossless: the index is below ALARM_CAPACITY, far inside u16.
                #[allow(clippy::cast_possible_truncation)]
                return Some(AlarmCode((self.word * 64 + bit) as u16));
            }
            self.word += 1;
        }
        None
    }
}

// ── Table ──────────────────────────────────────────────────────────────

/// Grades, debounce, stop attributes and whether new work is refused, per code: catalog
/// defaults plus model overrides (ADR-079 D2, Amendments 2 and 8). Plain data with no heap
/// behind it: a real-time loop reads it and takes another in its place without allocating
/// or freeing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlarmTable {
    grades: [AlarmGrade; CODES],
    debounce_ms: [u32; CODES],
    stop_modes: [StopMode; CODES],
    resume_hold_ms: [u32; CODES],
    /// A speed factor stricter than the grade's own, for one code (the warning steps of
    /// a safety scanner each slow the robot by their own amount).
    slow_factors: [Option<f64>; CODES],
    /// Whether a raised code refuses new work, where the model says other than its grade.
    blocks_work: [Option<bool>; CODES],
}

/// How many codes the catalog has.
const CODES: usize = CATALOG.len();

impl AlarmTable {
    /// The catalog defaults.
    #[must_use]
    pub fn catalog() -> Self {
        Self {
            grades: std::array::from_fn(|i| CATALOG[i].grade),
            debounce_ms: std::array::from_fn(|i| CATALOG[i].debounce_ms),
            stop_modes: std::array::from_fn(|i| default_stop_mode(CATALOG[i].code)),
            resume_hold_ms: [DEFAULT_RESUME_HOLD_MS; CODES],
            slow_factors: [None; CODES],
            blocks_work: [None; CODES],
        }
    }

    /// Overrides whether one code refuses new work while raised. A code that stops the
    /// robot refuses it whatever this says: [`Self::blocks_work`] reads the stop first.
    #[must_use]
    pub fn with_blocks_work(mut self, code: AlarmCode, blocks: bool) -> Self {
        self.blocks_work[code.index()] = Some(blocks);
        self
    }

    /// Overrides how one pausing code brings the robot to rest.
    #[must_use]
    pub fn with_stop_mode(mut self, code: AlarmCode, mode: StopMode) -> Self {
        self.stop_modes[code.index()] = mode;
        self
    }

    /// Overrides how long one pausing code must stay clear before the robot moves on.
    #[must_use]
    pub fn with_resume_hold(mut self, code: AlarmCode, ms: u32) -> Self {
        self.resume_hold_ms[code.index()] = ms;
        self
    }

    /// Sets a speed factor for one code, applied when it is stricter than the grade's.
    /// The caller keeps `factor` within `(0, 1]`.
    #[must_use]
    pub fn with_slow_factor(mut self, code: AlarmCode, factor: f64) -> Self {
        self.slow_factors[code.index()] = Some(factor);
        self
    }

    /// Overrides one code's grade for this model. A code the catalog stops the robot
    /// for can be raised but never lowered: [`Self::grade`] reads the catalog grade
    /// over a lower override.
    #[must_use]
    pub fn with_grade(mut self, code: AlarmCode, grade: AlarmGrade) -> Self {
        self.grades[code.index()] = grade;
        self
    }

    /// Overrides one code's debounce for this model.
    #[must_use]
    pub fn with_debounce(mut self, code: AlarmCode, ms: u32) -> Self {
        self.debounce_ms[code.index()] = ms;
        self
    }

    #[must_use]
    pub fn grade(&self, code: AlarmCode) -> AlarmGrade {
        let set = self.grades[code.index()];
        let catalog = CATALOG[code.index()].grade;
        if catalog.is_full_stop() {
            set.max(catalog)
        } else {
            set
        }
    }

    /// The grade of `code` among `active`: that of [`Self::grade`], but for the software
    /// protective field's, which is a danger at least once the robot is blocked for long
    /// ([`ActiveAlarms::blocked_long`]).
    #[must_use]
    pub fn grade_among(&self, active: &ActiveAlarms, code: AlarmCode) -> AlarmGrade {
        let grade = self.grade(code);
        if code == codes::SAFETY_FIELD_SW_PROTECTIVE && active.blocked_long() {
            grade.max(AlarmGrade::Danger)
        } else {
            grade
        }
    }

    /// Whether `grade` would lower a code the catalog stops the robot for.
    #[must_use]
    pub fn lowers_a_stop(code: AlarmCode, grade: AlarmGrade) -> bool {
        let catalog = CATALOG[code.index()].grade;
        catalog.is_full_stop() && grade < catalog
    }

    /// Zero for a code that stops the robot, by the catalog or by this table: a stop
    /// that waits for its input to settle is the hazard itself.
    #[must_use]
    pub fn debounce_ms(&self, code: AlarmCode) -> u32 {
        if self.stops(code) {
            0
        } else {
            self.debounce_ms[code.index()]
        }
    }

    /// How `code` brings the robot to rest while it pauses it.
    #[must_use]
    pub fn stop_mode(&self, code: AlarmCode) -> StopMode {
        self.stop_modes[code.index()]
    }

    /// How long `code` must stay clear before the robot moves on once it paused it.
    #[must_use]
    pub fn resume_hold_ms(&self, code: AlarmCode) -> u32 {
        self.resume_hold_ms[code.index()]
    }

    /// Whether `code` is a full stop in the catalog or in this table.
    #[must_use]
    pub fn stops(&self, code: AlarmCode) -> bool {
        CATALOG[code.index()].grade.is_full_stop() || self.grade(code).is_full_stop()
    }

    /// The alarms of `active` that stop the robot fully.
    #[must_use]
    pub fn full_stops(&self, active: &ActiveAlarms) -> ActiveAlarms {
        let mut stops = ActiveAlarms::NONE;
        for code in active.iter().filter(|c| self.grade(*c).is_full_stop()) {
            stops.raise(code);
        }
        stops
    }

    /// The worst grade among `active`, `None` when nothing is raised.
    #[must_use]
    pub fn worst(&self, active: &ActiveAlarms) -> Option<AlarmGrade> {
        active
            .iter()
            .map(|code| self.grade_among(active, code))
            .max()
    }

    /// The first code in catalog order that carries the worst grade — the one reported
    /// alongside the grade.
    #[must_use]
    pub fn representative(&self, active: &ActiveAlarms) -> Option<AlarmCode> {
        let worst = self.worst(active)?;
        active
            .iter()
            .find(|code| self.grade_among(active, *code) == worst)
    }

    /// Whether `code` pauses the robot while raised: every code graded `Danger`, and one
    /// that pauses it whatever its grade. A stop grade is not a pause: it latches, and
    /// its own path handles it.
    #[must_use]
    pub fn pauses(&self, code: AlarmCode) -> bool {
        let grade = self.grade(code);
        grade == AlarmGrade::Danger || (PAUSES.contains(code) && !grade.is_full_stop())
    }

    /// The pause the raised pausing codes ask for ([`Self::pauses`]), `None` when none
    /// is raised.
    #[must_use]
    pub fn pause(&self, active: &ActiveAlarms) -> Option<Pause> {
        active
            .iter()
            .filter(|code| self.pauses(*code))
            .map(|code| Pause {
                mode: self.stop_modes[code.index()],
                resume_hold_ms: self.resume_hold_ms[code.index()],
            })
            .reduce(|a, b| Pause {
                mode: if a.mode == StopMode::Immediate || b.mode == StopMode::Immediate {
                    StopMode::Immediate
                } else {
                    StopMode::Decelerate
                },
                resume_hold_ms: a.resume_hold_ms.max(b.resume_hold_ms),
            })
    }

    /// Whether `code` refuses new work while raised (ADR-079 Amendment 8). By default a
    /// code does from `Danger` up: a pausing robot would take the work and stand still,
    /// and a stop latches. A model may say otherwise for a code below a stop, never for a
    /// stop.
    #[must_use]
    pub fn blocks_work(&self, code: AlarmCode) -> bool {
        self.blocks_work_among(&ActiveAlarms::NONE, code)
    }

    /// Whether `code` refuses new work among `active`: [`Self::blocks_work`] by the
    /// grade it has there ([`Self::grade_among`]).
    #[must_use]
    pub fn blocks_work_among(&self, active: &ActiveAlarms, code: AlarmCode) -> bool {
        self.stops(code)
            || self.blocks_work[code.index()]
                .unwrap_or_else(|| self.grade_among(active, code) >= AlarmGrade::Danger)
    }

    /// The first raised alarm in `active` on which the robot ends a charge itself,
    /// through the charger's separation: a power alarm from Warning up, other than
    /// the state-of-charge bands, which are why the robot charges, a charge
    /// contactor the check after a charge could not see open, which tells of no risk
    /// and clears only once a later charge's check sees it open, and a `SoC` read
    /// ahead of the charge, which says the reading cannot be trusted, not that
    /// charging harms the pack. A stop grade needs no word here as well: safety
    /// opens the contactor itself. See ADR-079 Amendment 7, ADR-085 and ADR-090.
    #[must_use]
    pub fn stops_charge(&self, active: &ActiveAlarms) -> Option<AlarmCode> {
        const CHARGES_ON: [AlarmCode; 6] = [
            codes::BATTERY_SOC_CAUTION,
            codes::BATTERY_SOC_WARNING,
            codes::BATTERY_SOC_DANGER,
            codes::BATTERY_SOC_EMERGENCY,
            codes::CONTACTOR_OPEN_UNCONFIRMED,
            codes::CHARGE_SOC_AHEAD,
        ];
        active.iter().find(|&code| {
            !CHARGES_ON.contains(&code)
                && code.spec().category == AlarmCategory::Power
                && self.grade(code) >= AlarmGrade::Warning
        })
    }

    /// The raised code that refuses new work, `None` when none does: the first in catalog
    /// order among those of the worst grade, as [`Self::representative`] picks.
    #[must_use]
    pub fn blocking(&self, active: &ActiveAlarms) -> Option<AlarmCode> {
        let worst = active
            .iter()
            .filter(|code| self.blocks_work_among(active, *code))
            .map(|code| self.grade_among(active, code))
            .max()?;
        active.iter().find(|code| {
            self.blocks_work_among(active, *code) && self.grade_among(active, *code) == worst
        })
    }

    /// The strictest per-code speed factor among `active`, `None` when no raised code
    /// sets one.
    #[must_use]
    pub fn slow_factor(&self, active: &ActiveAlarms) -> Option<f64> {
        active
            .iter()
            .filter_map(|code| self.slow_factors[code.index()])
            .reduce(f64::min)
    }
}

impl Default for AlarmTable {
    fn default() -> Self {
        Self::catalog()
    }
}

// ── Debounce ───────────────────────────────────────────────────────────

/// Holds a raised alarm back until its source has kept it for the code's debounce time;
/// a chattering source never gets through. Clearing is immediate.
#[derive(Debug, Clone)]
pub struct AlarmFilter {
    raised_since_ms: Box<[Option<u64>]>,
}

impl AlarmFilter {
    #[must_use]
    pub fn new() -> Self {
        Self {
            raised_since_ms: vec![None; CATALOG.len()].into_boxed_slice(),
        }
    }

    /// The alarms of `raw` that have been held long enough at `now_ms` (monotonic).
    pub fn apply(&mut self, raw: &ActiveAlarms, table: &AlarmTable, now_ms: u64) -> ActiveAlarms {
        for (code, since) in CATALOG
            .iter()
            .map(|s| s.code)
            .zip(self.raised_since_ms.iter_mut())
        {
            if !raw.contains(code) {
                *since = None;
            } else if since.is_none() {
                *since = Some(now_ms);
            }
        }
        let mut held = ActiveAlarms::NONE;
        for code in raw.iter() {
            let since = self.raised_since_ms[code.index()].unwrap_or(now_ms);
            if now_ms.saturating_sub(since) >= u64::from(table.debounce_ms(code)) {
                held.raise(code);
            }
        }
        held
    }
}

impl Default for AlarmFilter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::codes::*;
    use super::*;

    /// Every code the battery's readings and its BMS raise is a battery alarm, and
    /// nothing else is: a battery code added to the catalog later is not reported
    /// as another alarm's grade.
    #[test]
    fn the_battery_alarms_are_the_battery_and_bms_codes() {
        for spec in CATALOG {
            let battery = spec.name.starts_with("BATTERY_") || spec.name.starts_with("BMS_");
            assert_eq!(BATTERY_ALARMS.contains(spec.code), battery, "{}", spec.name);
        }
        let mut raised = ActiveAlarms::NONE;
        raised.raise(BATTERY_SOC_CAUTION);
        raised.raise(IMU_COMM_LOSS);
        let battery = raised.within(&BATTERY_ALARMS);
        assert!(battery.contains(BATTERY_SOC_CAUTION));
        assert!(!battery.contains(IMU_COMM_LOSS));
    }

    #[test]
    fn each_stage_of_each_run_has_its_own_timeout_code() {
        for (run, name) in [
            (PioRun::Receive, "RECEIVE"),
            (PioRun::Deliver, "DELIVER"),
            (PioRun::Charge, "CHARGE"),
            (PioRun::Door, "DOOR"),
        ] {
            for stage in 0..PIO_STAGES {
                let code = pio_stage_timeout(run, stage).unwrap();
                assert_eq!(code.name(), format!("PIO_TIMEOUT_{name}_{stage:02}"));
                assert_eq!(
                    code.spec().grade,
                    AlarmGrade::Warning,
                    "the cause, not the stop"
                );
                assert_eq!(code.spec().category, AlarmCategory::Payload);
            }
            assert_eq!(pio_stage_timeout(run, PIO_STAGES), None);
        }
    }

    #[test]
    fn a_robot_halted_in_the_dock_or_failing_its_path_stops_for_a_person() {
        for code in [
            codes::PIO_HALTED_IN_DOCK,
            codes::PIO_HALTED_IN_DOOR,
            codes::PATH_LEG_UNDRIVABLE,
            codes::PRECISE_LEG_MISSED,
            codes::PATH_DEVIATION,
        ] {
            assert_eq!(code.spec().grade, AlarmGrade::Emergency, "{code:?}");
        }
    }

    /// What was raised between two takes is taken once, whatever was raised or
    /// lowered in between.
    #[test]
    fn alarms_raised_since_the_last_take_are_taken_once() {
        let since = RaisedSince::default();
        assert!(since.take().is_empty());
        let mut first = ActiveAlarms::NONE;
        first.raise(codes::PIO_TIMEOUT_RECEIVE_03);
        since.add(&first);
        since.add(&ActiveAlarms::NONE);
        let mut second = ActiveAlarms::NONE;
        second.raise(codes::EQUIPMENT_PAUSED);
        since.add(&second);

        let taken = since.take();
        assert!(
            taken.contains(codes::PIO_TIMEOUT_RECEIVE_03),
            "though down again"
        );
        assert!(taken.contains(codes::EQUIPMENT_PAUSED));
        assert!(since.take().is_empty(), "taken once");
    }

    /// The latest set stays to be read again until the next store replaces it.
    #[test]
    fn the_latest_alarms_are_read_as_last_stored() {
        let latest = LatestAlarms::default();
        assert!(latest.load().is_empty());
        let mut standing = ActiveAlarms::NONE;
        standing.raise(codes::PIO_TIMEOUT_RECEIVE_03);
        standing.raise(codes::SAFETY_SELF_TEST_NO_RESULT);
        assert_ne!(
            codes::PIO_TIMEOUT_RECEIVE_03.index() / 64,
            codes::SAFETY_SELF_TEST_NO_RESULT.index() / 64,
            "two words"
        );
        latest.store(&standing);
        assert_eq!(latest.load(), standing);
        assert_eq!(latest.load(), standing, "not taken by a read");
        let mut fewer = ActiveAlarms::NONE;
        fewer.raise(codes::SAFETY_SELF_TEST_NO_RESULT);
        latest.store(&fewer);
        assert_eq!(latest.load(), fewer, "replaced, not joined");
        latest.store(&ActiveAlarms::NONE);
        assert!(latest.load().is_empty());
    }

    #[test]
    fn catalog_numbers_follow_declaration_and_names_are_unique() {
        for (i, spec) in CATALOG.iter().enumerate() {
            assert_eq!(spec.code.index(), i, "{}", spec.name);
            assert_eq!(AlarmCode::from_name(spec.name), Some(spec.code));
            assert!(
                spec.name
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'),
                "{}",
                spec.name
            );
        }
    }

    /// Every code says what clears it: a warning or a caution clears itself, by its
    /// source or by what the robot observes, never by a person; a warning that
    /// something is not confirmed says what confirms it; written evidence is never
    /// empty. See ADR-079 Amendment 10.
    #[test]
    fn every_code_says_what_clears_it() {
        for spec in CATALOG {
            if let Clears::Observed(evidence) = spec.clears {
                assert!(!evidence.trim().is_empty(), "{}", spec.name);
            }
            if spec.grade <= AlarmGrade::Warning {
                assert_ne!(spec.clears, Clears::Reset, "{} clears itself", spec.name);
            }
            if spec.name.ends_with("_UNCONFIRMED") && spec.grade <= AlarmGrade::Warning {
                assert!(
                    matches!(spec.clears, Clears::Observed(_)),
                    "{} says what confirms it",
                    spec.name
                );
            }
        }
    }

    #[test]
    fn raising_twice_is_one_alarm_and_changes_are_per_code() {
        let mut before = ActiveAlarms::NONE;
        before.raise(BMS_CELL_OV_WARNING);

        let mut after = before;
        after.raise(BMS_CELL_OV_WARNING);
        after.raise(BMS_CELL_IMBALANCE); // same grade, a different alarm
        assert_eq!(after.iter().count(), 2);

        let changes: Vec<_> = before.changes(&after).collect();
        assert_eq!(changes, vec![(BMS_CELL_IMBALANCE, true)]);

        let mut cleared = after;
        cleared.set(BMS_CELL_OV_WARNING, false);
        let changes: Vec<_> = after.changes(&cleared).collect();
        assert_eq!(changes, vec![(BMS_CELL_OV_WARNING, false)]);
    }

    #[test]
    fn bits_in_every_word_are_found() {
        let mut active = ActiveAlarms::NONE;
        let last = AlarmCode(u16::try_from(ALARM_CAPACITY - 2).unwrap());
        active.words[0] = 1;
        active.words[WORDS - 1] = 1 << 62;
        let found: Vec<_> = active.iter().map(AlarmCode::index).collect();
        assert_eq!(found, vec![0, last.index()]);

        // The mark of a long block is none of them.
        let mut marked = ActiveAlarms::NONE;
        marked.set_blocked_long(true);
        assert!(marked.is_empty() && marked.iter().next().is_none());
        assert_eq!(ActiveAlarms::NONE.changes(&marked).count(), 0);
        assert_ne!(marked, ActiveAlarms::NONE, "yet a reader sees it change");
    }

    #[test]
    fn a_model_override_moves_the_worst_grade_and_its_representative() {
        let mut active = ActiveAlarms::NONE;
        active.raise(BATTERY_SOC_WARNING);
        active.raise(CHARGE_NO_CURRENT);

        let table = AlarmTable::catalog();
        assert_eq!(table.worst(&active), Some(AlarmGrade::Warning));
        assert_eq!(table.representative(&active), Some(BATTERY_SOC_WARNING));

        let table = table.with_grade(CHARGE_NO_CURRENT, AlarmGrade::Danger);
        assert_eq!(table.worst(&active), Some(AlarmGrade::Danger));
        assert_eq!(table.representative(&active), Some(CHARGE_NO_CURRENT));
        assert_eq!(table.worst(&ActiveAlarms::NONE), None);
    }

    #[test]
    fn debounce_holds_a_chattering_source_back() {
        let table = AlarmTable::catalog().with_debounce(BMS_CALIBRATION_INVALID, 100);
        let mut filter = AlarmFilter::new();
        let mut raw = ActiveAlarms::NONE;
        raw.raise(BMS_CALIBRATION_INVALID);
        raw.raise(BMS_CELL_IMBALANCE); // no debounce: through at once

        let held = filter.apply(&raw, &table, 0);
        assert!(!held.contains(BMS_CALIBRATION_INVALID));
        assert!(held.contains(BMS_CELL_IMBALANCE));

        // Chatter: dropped at 50 ms, back at 60 ms — the clock restarts.
        let _ = filter.apply(&ActiveAlarms::NONE, &table, 50);
        assert!(
            !filter
                .apply(&raw, &table, 60)
                .contains(BMS_CALIBRATION_INVALID)
        );
        assert!(
            !filter
                .apply(&raw, &table, 150)
                .contains(BMS_CALIBRATION_INVALID)
        );
        assert!(
            filter
                .apply(&raw, &table, 160)
                .contains(BMS_CALIBRATION_INVALID)
        );
    }

    #[test]
    fn a_stopping_code_can_be_raised_but_never_lowered() {
        let table = AlarmTable::catalog()
            .with_grade(INTERLOCK_ESTOP_INPUT, AlarmGrade::Caution)
            .with_grade(ESTOP_REQUESTED, AlarmGrade::Critical)
            .with_grade(BATTERY_SOC_WARNING, AlarmGrade::Caution);
        assert_eq!(table.grade(INTERLOCK_ESTOP_INPUT), AlarmGrade::Emergency);
        assert_eq!(table.grade(ESTOP_REQUESTED), AlarmGrade::Critical);
        assert_eq!(
            table.grade(BATTERY_SOC_WARNING),
            AlarmGrade::Caution,
            "not a stop: free"
        );
        assert!(AlarmTable::lowers_a_stop(
            INTERLOCK_ESTOP_INPUT,
            AlarmGrade::Danger
        ));
        assert!(!AlarmTable::lowers_a_stop(
            INTERLOCK_ESTOP_INPUT,
            AlarmGrade::Critical
        ));
    }

    #[test]
    fn a_software_protective_field_stops_at_once_and_holds_three_seconds() {
        let table = AlarmTable::catalog();
        let mut active = ActiveAlarms::NONE;
        active.raise(SAFETY_FIELD_SW_PROTECTIVE);
        assert_eq!(
            table.pause(&active),
            Some(Pause {
                mode: StopMode::Immediate,
                resume_hold_ms: DEFAULT_RESUME_HOLD_MS,
            })
        );
        assert!(
            table.stops(SAFETY_FIELD_HW_PROTECTIVE),
            "a person resets it"
        );
    }

    #[test]
    fn new_work_is_refused_from_danger_up_unless_the_model_says_otherwise() {
        let table = AlarmTable::catalog();
        assert!(!table.blocks_work(codes::LOCALIZATION_DEGRADED), "caution");
        assert!(!table.blocks_work(codes::BATTERY_SOC_WARNING), "warning");
        assert!(table.blocks_work(codes::LOCALIZATION_LOST), "danger");
        assert!(table.blocks_work(codes::ESTOP_REQUESTED), "emergency");
        assert!(table.blocks_work(codes::CRITICAL_FAULT), "critical");

        let table = AlarmTable::catalog()
            .with_blocks_work(codes::BATTERY_SOC_WARNING, true)
            .with_blocks_work(codes::LOCALIZATION_LOST, false)
            .with_blocks_work(codes::ESTOP_REQUESTED, false);
        assert!(table.blocks_work(codes::BATTERY_SOC_WARNING));
        assert!(!table.blocks_work(codes::LOCALIZATION_LOST));
        assert!(
            table.blocks_work(codes::ESTOP_REQUESTED),
            "a stop always refuses"
        );
        // A raised grade carries the default with it.
        let raised =
            AlarmTable::catalog().with_grade(codes::BATTERY_SOC_WARNING, AlarmGrade::Danger);
        assert!(raised.blocks_work(codes::BATTERY_SOC_WARNING));
    }

    #[test]
    fn the_blocking_code_is_the_worst_of_those_that_refuse_work() {
        let table = AlarmTable::catalog();
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::LOCALIZATION_DEGRADED);
        active.raise(codes::BATTERY_SOC_WARNING);
        assert_eq!(table.blocking(&active), None, "only codes that let work in");

        active.raise(codes::LOCALIZATION_LOST);
        assert_eq!(table.blocking(&active), Some(codes::LOCALIZATION_LOST));
        active.raise(codes::ESTOP_REQUESTED);
        assert_eq!(table.blocking(&active), Some(codes::ESTOP_REQUESTED));

        // A warning the model makes refuse work is named over nothing else.
        let table = AlarmTable::catalog().with_blocks_work(codes::BATTERY_SOC_WARNING, true);
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::LOCALIZATION_DEGRADED);
        active.raise(codes::BATTERY_SOC_WARNING);
        assert_eq!(table.blocking(&active), Some(codes::BATTERY_SOC_WARNING));
    }

    #[test]
    fn a_stopping_code_is_never_held_back() {
        let table = AlarmTable::catalog()
            .with_debounce(INTERLOCK_ESTOP_INPUT, 1000)
            .with_debounce(BMS_CALIBRATION_INVALID, 1000)
            .with_grade(BMS_CALIBRATION_INVALID, AlarmGrade::Emergency);
        let mut filter = AlarmFilter::new();
        let mut raw = ActiveAlarms::NONE;
        raw.raise(INTERLOCK_ESTOP_INPUT);
        raw.raise(BMS_CALIBRATION_INVALID);
        let held = filter.apply(&raw, &table, 0);
        assert!(held.contains(INTERLOCK_ESTOP_INPUT), "catalog stop");
        assert!(
            held.contains(BMS_CALIBRATION_INVALID),
            "raised to a stop by the model"
        );
    }

    #[test]
    fn a_bms_sensor_fault_stops_as_a_missing_temperature_does() {
        let table = AlarmTable::catalog();
        assert_eq!(table.grade(BMS_SENSOR_FAULT), AlarmGrade::Emergency);
        assert_eq!(
            table.grade(BMS_SENSOR_FAULT),
            table.grade(BATTERY_TEMP_INVALID),
            "one fault, whichever way the driver shows it"
        );
    }

    /// A charge ends at the robot's word on a power alarm from Warning up, but not on
    /// the state-of-charge bands it charges for, nor on another category's alarm.
    #[test]
    fn a_power_alarm_from_warning_up_stops_a_charge_and_the_charge_bands_do_not() {
        let table = AlarmTable::catalog();
        let raised = |codes: &[AlarmCode]| {
            let mut active = ActiveAlarms::NONE;
            for code in codes {
                active.raise(*code);
            }
            table.stops_charge(&active)
        };
        assert_eq!(raised(&[]), None);
        assert_eq!(
            raised(&[codes::BATTERY_SOC_WARNING, codes::BATTERY_SOC_DANGER]),
            None
        );
        assert_eq!(raised(&[codes::LOCALIZATION_LOST]), None, "not power");
        assert_eq!(
            raised(&[codes::BATTERY_SOC_WARNING, codes::CHARGE_NO_CURRENT]),
            Some(codes::CHARGE_NO_CURRENT)
        );
        assert_eq!(
            raised(&[codes::BATTERY_TEMP_WARNING]),
            Some(codes::BATTERY_TEMP_WARNING)
        );
        let lowered =
            AlarmTable::catalog().with_grade(codes::CHARGE_NO_CURRENT, AlarmGrade::Caution);
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::CHARGE_NO_CURRENT);
        assert_eq!(lowered.stops_charge(&active), None, "a model may lower it");
    }

    /// A charge contactor the check after a charge could not see open ends no charge:
    /// the next charge's check is what clears it. Any other power warning still does.
    #[test]
    fn an_unconfirmed_charge_contactor_ends_no_charge() {
        let table = AlarmTable::catalog();
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::CONTACTOR_OPEN_UNCONFIRMED);
        assert_eq!(table.stops_charge(&active), None);
        active.raise(codes::BMS_CALIBRATION_INVALID);
        assert_eq!(
            table.stops_charge(&active),
            Some(codes::BMS_CALIBRATION_INVALID)
        );
    }

    /// A `SoC` read ahead of the charge is a reading not to be trusted: the charge
    /// goes on. A charger that delivers no current still ends it.
    #[test]
    fn a_soc_read_ahead_of_the_charge_ends_no_charge() {
        let table = AlarmTable::catalog();
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::CHARGE_SOC_AHEAD);
        assert_eq!(table.stops_charge(&active), None);
        active.raise(codes::CHARGE_NO_CURRENT);
        assert_eq!(table.stops_charge(&active), Some(codes::CHARGE_NO_CURRENT));
    }

    /// A host short of memory refuses new work only at Danger, and never ends a charge:
    /// the robot is not driving then, and the charge only adds what it runs on.
    #[test]
    fn a_host_short_of_memory_refuses_work_at_danger_and_never_stops_a_charge() {
        let table = AlarmTable::catalog();
        let bands = [
            codes::HOST_MEMORY_CAUTION,
            codes::HOST_MEMORY_WARNING,
            codes::HOST_MEMORY_DANGER,
        ];
        let blocks: Vec<bool> = bands.iter().map(|c| table.blocks_work(*c)).collect();
        assert_eq!(blocks, [false, false, true]);
        let mut active = ActiveAlarms::NONE;
        for code in bands {
            active.raise(code);
        }
        assert_eq!(table.stops_charge(&active), None);
    }
}
