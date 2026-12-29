//! `ModelConfig` — per-robot-model assembly configuration. See ADR-006.
//!
//! A robot model is described by a `ModelConfig.toml`: which algorithm
//! strategies, devices, attachment, and teleop binding to assemble. This
//! module is the **plugin-agnostic schema + parser** — it names selections as
//! strings and carries device params as a flexible map, but does *not* know
//! which concrete plugin a string maps to. The concrete registry (string →
//! constructor) lives in the assembly layer (`servers/robot`), because only
//! that layer may depend on `plugins/` crates (ADR-016 layering). A bundle is
//! the compiled plugin set; this toml selects and parameterizes within it. See
//! ADR-014.

use std::collections::{BTreeMap, BTreeSet};

use probe_robot::alarm::{CATALOG, DEFAULT_RESUME_HOLD_MS};
use probe_robot::fleet_alarms::is_safety_bound;
use probe_robot::{
    AlarmCode, AlarmGrade, AlarmTable, BatteryTemperatureLimits, FieldSet, FieldSetConfig,
    FieldSetSpec, FieldSizing, KinematicsModel, LegTuning, Situation, SpeedGuard,
    StartWarningConfig, StopMode, TransferSide,
};
use serde::Deserialize;

use crate::judged_by::JudgedBy;
use crate::realtime::RealtimeConfig;
use crate::teleop::TeleopBinding;

/// Error parsing a [`ModelConfig`].
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The TOML failed to parse / deserialize into the schema.
    #[error("invalid model config: {0}")]
    Parse(String),
    /// The `[[deck]]` sections do not make a payload deck.
    #[error("[[deck]]: {0}")]
    Deck(String),
    /// An `[alarms.<code>]` section names a code the catalog does not have.
    #[error("unknown alarm code in [alarms]: {0}")]
    UnknownAlarm(String),
    /// An `[alarms.<code>]` section debounces a code that stops the robot.
    #[error("[alarms.{0}] debounce_ms: a code that stops the robot cannot be debounced")]
    StopDebounced(String),
    /// An `[alarms.<code>]` section lowers the grade of a code the catalog stops the robot for.
    #[error("[alarms.{0}] grade: a code that stops the robot can be raised, not lowered")]
    StopLowered(String),
    /// An `[alarms.<code>]` section gives a stop mode, resume hold or slow factor to a code
    /// that stops the robot: a stop latches until a person clears it.
    #[error(
        "[alarms.{0}] stop, resume_hold_ms and slow_factor apply to codes that pause or slow \
         the robot; this code stops it until a person clears it"
    )]
    StopAttribute(String),
    /// An `[alarms.<code>]` section's slow factor is outside `(0, 1]`.
    #[error("[alarms.{0}] slow_factor must be above 0 and at most 1")]
    SlowFactor(String),
    /// An `[alarms.<code>]` section lets new work in under a code that stops the robot.
    #[error("[alarms.{0}] blocks_work: a code that stops the robot always refuses new work")]
    StopAdmitsWork(String),
    /// A `[[safety_fields.sets]]` entry names a situation there is none of.
    #[error("unknown situation in [[safety_fields.sets]]: {0}")]
    UnknownSituation(String),
    /// `[safety_fields]` does not describe a usable set of fields.
    #[error("[safety_fields] {0}")]
    FieldSets(#[from] probe_robot::FieldSetError),
    /// The `[system_panel]` long press is not a number of seconds from 1 to 60.
    #[error("[system_panel] long_press_s must be a number of seconds from 1 to 60")]
    LongPress,
    /// `[self_test]` asks for a step this build cannot carry out.
    #[error("[self_test] {0}")]
    SelfTest(&'static str),
    /// The `[battery_temperature]` limits, the defaults standing in for any left out,
    /// are out of range or out of order.
    #[error("[battery_temperature] {0}")]
    BatteryTemperature(&'static str),
    /// A `[start_warning]` time is not a number of seconds from 0 to an hour.
    #[error("[start_warning] {0} must be a number of seconds from 0 to 3600")]
    StartWarning(&'static str),
    /// The first-pose timeout is not a number of seconds from 0 up.
    #[error("[algorithms.localization] initial_pose_timeout_s must be a number of seconds from 0")]
    FirstPoseTimeout,
    /// A `[docking]` tolerance is not a positive, finite number.
    #[error("[docking] {0} must be a positive number")]
    Docking(&'static str),
    /// A `[precise_drive]` value is not a positive, finite number, or out of order
    /// with another.
    #[error("[precise_drive] {0}")]
    PreciseDrive(&'static str),
    /// A `[curve_drive]` value is not a positive, finite number.
    #[error("[curve_drive] {0} must be a positive number")]
    CurveDrive(&'static str),
    /// The `[drive]` wheelbase is not a positive, finite number.
    #[error("[drive] wheelbase_m must be a positive number")]
    Wheelbase,
    /// The `[drive]` steering limit is not a number from 1 to 180 degrees.
    #[error("[drive] max_steer_deg must be from 1 to 180")]
    SteerAngle,
    /// A single-steer drive that cannot turn on the spot names no
    /// `[curve_drive]`: it rounds its path's corners off, and drives no curve
    /// without it.
    #[error(
        "[curve_drive] is needed: a SingleSteer wheel steering under 90° rounds its path's corners off"
    )]
    CornersNeedCurves,
    /// A `[[transfer_sides]]` entry (0-based) has an angle that is not a number or
    /// a reach that is negative or not a number.
    #[error("[[transfer_sides]] entry {0}: angle_rad must be a number")]
    TransferSide(usize),
    /// A `[[charge_sides]]` entry (0-based) has an angle that is not a number.
    #[error("[[charge_sides]] entry {0}: angle_rad must be a number")]
    ChargeSide(usize),
    /// A `[fork]` value is out of its range.
    #[error("[fork] {0}")]
    Fork(&'static str),
    /// A `[behavior_check]` value is out of its range.
    #[error("[behavior_check] {0}")]
    BehaviorCheck(&'static str),
    /// A `[simulation.steer_fault]` names a wheel the drive does not steer.
    #[error("[simulation.steer_fault] {0}")]
    SteerFault(&'static str),
}

/// `[behavior_check]`: what the robot checks of its own behaviour at set times, as a
/// unit test is run, beyond what it checks at start-up. A check that fails raises its
/// alarm at once. Absent, the robot checks nothing then. See ADR-090.
///
/// ```toml
/// [behavior_check]
/// after_charge = ["contactor", "steer"]
/// every_charges = 1
///
/// [behavior_check.steer]        # optional, "steer" above or not; a value left out is its default
/// sweep_deg = 10
/// tolerance_deg = 1
/// settle_ms = 100
/// move_ms = 1000
///
/// [[behavior_check.steer.switches]]
/// wheel = 0                     # 0 = the single-steer or front wheel, 1 = the rear one
/// input = "positive"            # negative | positive | home
/// from_deg = 5
/// to_deg = 98
/// ```
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BehaviorCheckSection {
    /// The checks after a charge, on the charger before the robot drives out or
    /// stays there.
    #[serde(default)]
    pub after_charge: Vec<AfterChargeCheck>,
    /// Checks after every this many charges begun over the robot's life: 1, the
    /// default, after every one.
    #[serde(default = "BehaviorCheckSection::every_charge")]
    pub every_charges: u32,
    /// How the steering is checked, when it is.
    #[serde(default)]
    pub steer: Option<SteerCheckSection>,
}

/// `[behavior_check.steer]`: how the steering is checked after a charge, standing
/// still. A value left out is the check's default.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteerCheckSection {
    /// How far each wheel is turned either way, degrees.
    pub sweep_deg: Option<f64>,
    /// How far off the angle asked a wheel may settle, degrees.
    pub tolerance_deg: Option<f64>,
    /// How long a wheel stays within the tolerance to count as there, ms.
    pub settle_ms: Option<u64>,
    /// How long one turn may take to get there, ms.
    pub move_ms: Option<u64>,
    /// The limit and home switches fitted, and where each detects its cam.
    #[serde(default)]
    pub switches: Vec<SteerSwitchEntry>,
}

/// `[[behavior_check.steer.switches]]`: one switch fitted on a steering wheel.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteerSwitchEntry {
    /// 0 for the single-steer or front wheel, 1 for the rear one.
    pub wheel: usize,
    pub input: SteerSwitchInput,
    /// Where on the wheel's angle the switch begins to detect its cam, degrees.
    pub from_deg: f64,
    /// Where it stops detecting it, degrees.
    pub to_deg: f64,
}

/// A steering drive's switch input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteerSwitchInput {
    Negative,
    Positive,
    Home,
}

/// A check after a charge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterChargeCheck {
    /// The charge contactor, opened as the charge ended, reads open with its
    /// auxiliary contact agreeing.
    Contactor,
    /// Each steering wheel, turned either way and back standing still, reads as
    /// asked, its switches agreeing.
    Steer,
}

impl BehaviorCheckSection {
    const fn every_charge() -> u32 {
        1
    }

    /// A model that checks nothing.
    pub(crate) const fn nothing() -> Self {
        Self {
            after_charge: Vec::new(),
            every_charges: Self::every_charge(),
            steer: None,
        }
    }

    fn check(&self) -> Result<(), ConfigError> {
        if self.every_charges == 0 {
            return Err(ConfigError::BehaviorCheck(
                "every_charges must be at least 1",
            ));
        }
        Ok(())
    }

    /// Whether the robot checks its charge contactor after a charge.
    #[must_use]
    pub fn checks_contactor(&self) -> bool {
        self.after_charge.contains(&AfterChargeCheck::Contactor)
    }

    /// How the robot checks its steering after a charge; `None` when it does not.
    #[must_use]
    pub fn steer_check(&self) -> Option<probe_robot::steer_check::SteerCheckSpec> {
        self.after_charge
            .contains(&AfterChargeCheck::Steer)
            .then(|| self.steer_spec())
    }

    /// How the steering is checked when it is, whether or not the robot does after a
    /// charge.
    fn steer_spec(&self) -> probe_robot::steer_check::SteerCheckSpec {
        use probe_robot::drive::{SteerSwitch, SwitchInput};
        let mut spec = probe_robot::steer_check::SteerCheckSpec::default();
        let Some(section) = &self.steer else {
            return spec;
        };
        if let Some(deg) = section.sweep_deg {
            spec.sweep_rad = deg.to_radians();
        }
        if let Some(deg) = section.tolerance_deg {
            spec.tolerance_rad = deg.to_radians();
        }
        spec.settle_ms = section.settle_ms.unwrap_or(spec.settle_ms);
        spec.move_ms = section.move_ms.unwrap_or(spec.move_ms);
        spec.switches = section
            .switches
            .iter()
            .map(|entry| SteerSwitch {
                steer: entry.wheel,
                input: match entry.input {
                    SteerSwitchInput::Negative => SwitchInput::Negative,
                    SteerSwitchInput::Positive => SwitchInput::Positive,
                    SteerSwitchInput::Home => SwitchInput::Home,
                },
                from_rad: entry.from_deg.to_radians(),
                to_rad: entry.to_deg.to_radians(),
            })
            .collect();
        spec
    }

    /// Whether the checks after a charge are due once the robot has begun `charges`
    /// over its life, the one ending among them: after every
    /// [`every_charges`](Self::every_charges)-th. A robot that keeps no count checks
    /// after every one.
    #[must_use]
    pub fn due_after(&self, charges: Option<u64>) -> bool {
        charges.is_none_or(|n| n % u64::from(self.every_charges.max(1)) == 0)
    }
}

/// A complete per-model assembly configuration.
///
/// An unknown top-level key is refused: a misspelt section would otherwise be dropped
/// without a word, and the model would run without it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelConfig {
    /// Robot-level settings.
    pub robot: RobotSection,
    /// What the robot checks at start-up beyond the checks it always makes.
    pub self_test: SelfTestSection,
    /// What the robot checks of its own behaviour at set times. Absent, it checks
    /// nothing then.
    #[serde(default)]
    pub behavior_check: Option<BehaviorCheckSection>,
    /// Algorithm strategy selections (localization / navigation / perception).
    #[serde(default)]
    pub algorithms: AlgorithmsSection,
    /// Device set to assemble and manage.
    #[serde(default)]
    pub devices: Vec<DeviceSection>,
    /// Optional Direct-Control attachment sub-runtime.
    #[serde(default)]
    pub attachment: Option<AttachmentSection>,
    /// The slots of a robot that carries several payloads, each with the transfer
    /// device that works it, in place of `[attachment]`.
    #[serde(default)]
    pub deck: Vec<DeckSection>,
    /// Optional manual-input teleop binding.
    #[serde(default)]
    pub teleop: Option<TeleopBinding>,
    /// Real-time process settings. Absent means [`RealtimeMode::Auto`].
    ///
    /// [`RealtimeMode::Auto`]: crate::realtime::RealtimeMode::Auto
    #[serde(default)]
    pub realtime: RealtimeConfig,
    /// This model's overrides of the alarm catalog, keyed by code name
    /// (ADR-079 D2), e.g. `[alarms.BATTERY_SOC_WARNING]` with `grade = "Danger"`.
    #[serde(default)]
    pub alarms: BTreeMap<String, AlarmOverride>,
    /// How long every pausing code that names no hold of its own must stay clear before
    /// the robot moves on, ms. No key of the file: a fleet's settings lay it over.
    #[serde(skip)]
    pub alarm_resume_hold_ms: Option<u32>,
    /// How long the robot is blocked before that alarm rises to a danger, ms. No key of
    /// the file: a fleet's settings lay it over, the same for every robot of the site.
    #[serde(skip)]
    pub blocked_danger_ms: Option<u32>,
    /// Present for a simulated robot: how much of it is simulated (ADR-011).
    #[serde(default)]
    pub simulation: Option<SimulationSection>,
    /// The safety scanner's field sets, for a model whose scanner switches them.
    #[serde(default)]
    pub safety_fields: Option<SafetyFieldsSection>,
    /// The cell temperatures the battery is judged by. Absent, or one left out, takes
    /// the defaults: 50, 55 and 60 °C, and −10 on the cold side.
    #[serde(default)]
    pub battery_temperature: Option<BatteryTemperatureSection>,
    /// The warning before an automatic start after a long standstill. Absent, or a time
    /// left out, takes the defaults: warned after 10 s standing, for 2 s.
    #[serde(default)]
    pub start_warning: Option<StartWarningSection>,
    /// The system panel's reset button. Absent takes the default long press, 10 s.
    #[serde(default)]
    pub system_panel: Option<SystemPanelSection>,
    /// How far this model may stand from a port's docking pose and still transfer,
    /// where the port sets no tolerance of its own.
    #[serde(default)]
    pub docking: Option<DockingSection>,
    /// How this model drives a leg with a held heading, docking included. Absent,
    /// or a value left out, takes the defaults.
    #[serde(default)]
    pub precise_drive: Option<PreciseDriveSection>,
    /// How this model drives a link drawn as a curve. Absent, it drives none.
    #[serde(default)]
    pub curve_drive: Option<CurveDriveSection>,
    /// The drive's kinematics. Absent is a differential drive.
    #[serde(default)]
    pub drive: Option<DriveSection>,
    /// The faces the robot's transfer devices work through, one entry a face.
    /// None is one device at the front, worked from the body centre.
    #[serde(default)]
    pub transfer_sides: Vec<TransferSideSection>,
    /// The faces the robot's charge contacts sit on, one entry a face; a charger
    /// is driven into with one of them facing in. None is contacts at the front.
    /// The fleet is not told: it sends the robot to charge, and the robot judges
    /// the charger's dock by its own contacts.
    #[serde(default)]
    pub charge_sides: Vec<TransferSideSection>,
    /// How the robot works a port with the fork on its lift. Absent, the robot
    /// transfers with its conveyor.
    #[serde(default)]
    pub fork: Option<ForkSection>,
}

/// `[self_test]`: what the robot checks at start-up by commanding or moving, beyond
/// the checks it always makes without moving (every device answers in its time).
///
/// Every model carries it, a model with nothing to test included, so what a model
/// tests is always written down; no key but `block_work_until_tested` has a default.
/// A step this build cannot carry out is refused at start-up, never skipped as if it
/// had passed. See ADR-090.
///
/// ```toml
/// [self_test]
/// brake = "none"                  # none | feedback | holding_torque
/// brake_release_test = false
/// # level_limit_deg = 2.0         # with brake_release_test = true
/// main_contactor = "plc"          # plc | open_request | none
/// # main_contactor_reclose = "plc_auto"   # with open_request: plc_auto | manual_reset
/// localization_motion = "none"    # none | rotate_in_place
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelfTestSection {
    pub brake: BrakeTest,
    /// Release the brakes and engage them again, on a robot with an IMU fitted.
    pub brake_release_test: bool,
    /// How far from level, by its IMU, the robot may stand for the brake release
    /// test, in degrees; required with it, refused without it.
    #[serde(default)]
    pub level_limit_deg: Option<f64>,
    pub main_contactor: MainContactorTest,
    /// How the main contactor closes again after `open_request`; required with it.
    #[serde(default)]
    pub main_contactor_reclose: Option<ContactorReclose>,
    pub localization_motion: LocalizationMotion,
    /// A site option: refuse work until the steps that move have been carried out.
    #[serde(default)]
    pub block_work_until_tested: bool,
}

/// How the brake is tested at start-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrakeTest {
    /// Nothing to test: no brake, or one that reports nothing back.
    None,
    /// Engage, and read the release switches report engaged.
    Feedback,
    /// Hold against the drive's torque.
    HoldingTorque,
}

/// Who checks the main contactor at start-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MainContactorTest {
    /// The safety PLC does; the robot reads the result.
    Plc,
    /// The robot reads it open since it started, asking for it open when it finds
    /// it conducting.
    OpenRequest,
    /// Nobody.
    None,
}

/// How the main contactor closes again after the robot opened it at start-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactorReclose {
    PlcAuto,
    ManualReset,
}

/// How the robot moves to find its first pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalizationMotion {
    None,
    RotateInPlace,
}

/// The steepest stand a model may allow for the brake release test, in degrees: a
/// limit above it is a slip of the pen, not a slope a released robot stays on.
const MAX_LEVEL_LIMIT_DEG: f64 = 10.0;

impl SelfTestSection {
    /// How far from level the robot may stand for the brake release test, in rad;
    /// `None` when the model does not run it.
    #[must_use]
    pub fn release_test_limit_rad(&self) -> Option<f64> {
        self.level_limit_deg
            .filter(|_| self.brake_release_test)
            .map(f64::to_radians)
    }

    /// Refuses a step this build cannot carry out, an open request without how the
    /// contactor closes again, and a reclose without the request it follows.
    ///
    /// # Errors
    /// [`ConfigError::SelfTest`] naming the key.
    pub fn check(&self) -> Result<(), ConfigError> {
        match self.brake {
            BrakeTest::None | BrakeTest::Feedback => {}
            BrakeTest::HoldingTorque => {
                return Err(ConfigError::SelfTest(
                    "brake = \"holding_torque\" needs a drive port, which this build does not have",
                ));
            }
        }
        match (self.brake_release_test, self.level_limit_deg) {
            (true, None) => {
                return Err(ConfigError::SelfTest(
                    "brake_release_test = true needs level_limit_deg",
                ));
            }
            (true, Some(deg)) if !(deg.is_finite() && deg > 0.0 && deg <= MAX_LEVEL_LIMIT_DEG) => {
                return Err(ConfigError::SelfTest(
                    "level_limit_deg must be above 0 and at most 10",
                ));
            }
            (true, Some(_)) if self.brake != BrakeTest::Feedback => {
                return Err(ConfigError::SelfTest(
                    "brake_release_test = true needs brake = \"feedback\": the release switches tell the brakes engaged again",
                ));
            }
            (false, Some(_)) => {
                return Err(ConfigError::SelfTest(
                    "level_limit_deg goes with brake_release_test = true only",
                ));
            }
            _ => {}
        }
        match (self.main_contactor, self.main_contactor_reclose) {
            (MainContactorTest::OpenRequest, None) => {
                return Err(ConfigError::SelfTest(
                    "main_contactor = \"open_request\" needs main_contactor_reclose: plc_auto or manual_reset",
                ));
            }
            (MainContactorTest::Plc | MainContactorTest::None, Some(_)) => {
                return Err(ConfigError::SelfTest(
                    "main_contactor_reclose goes with main_contactor = \"open_request\" only",
                ));
            }
            _ => {}
        }
        if self.localization_motion == LocalizationMotion::RotateInPlace {
            return Err(ConfigError::SelfTest(
                "localization_motion = \"rotate_in_place\": this build does not move to find the first pose",
            ));
        }
        Ok(())
    }
}

/// `[system_panel]`: the reset button on the robot's system panel. A press held for
/// `long_press_s` or longer asks for a system reset, a shorter one an alarm reset.
///
/// ```toml
/// [system_panel]
/// long_press_s = 10
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemPanelSection {
    pub long_press_s: Option<f64>,
}

/// `[drive]`: the kinematics the robot drives with.
///
/// ```toml
/// [drive]
/// kinematics = "Mecanum"   # Differential | Mecanum | SingleSteer | DoubleSteer
/// wheelbase_m = 0.6        # default 0.5
/// max_steer_deg = 90       # SingleSteer only: how far the wheel steers, default 45
/// brakes_without_regen = true   # slows through a braking resistor, default false
/// ```
///
/// A single-steer wheel that steers to 90° or more turns the robot on the spot
/// about its fixed axle; one that steers less rounds its path's corners off.
///
/// A drive that slows the robot without feeding the pack is not held to the pack's
/// charge-current limit when it slows down. Left out, the robot takes it that it
/// is, and keeps to the speeds that limit lets it slow down from. See ADR-099.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriveSection {
    pub kinematics: KinematicsModel,
    pub wheelbase_m: Option<f64>,
    pub max_steer_deg: Option<f64>,
    #[serde(default)]
    pub brakes_without_regen: bool,
}

/// `[[transfer_sides]]`: one face a transfer device works through, and
/// `[[charge_sides]]`: one face charge contacts sit on. See ADR-094.
///
/// ```toml
/// [[transfer_sides]]
/// angle_rad = 1.5708   # front 0, left π/2, back π, right −π/2
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferSideSection {
    pub angle_rad: f64,
}

/// The faces `entries` name, or `error` with the first whose angle is not a number.
fn faces(
    entries: &[TransferSideSection],
    error: fn(usize) -> ConfigError,
) -> Result<Vec<TransferSide>, ConfigError> {
    entries
        .iter()
        .enumerate()
        .map(|(i, side)| {
            if side.angle_rad.is_finite() {
                Ok(TransferSide {
                    angle_rad: side.angle_rad,
                })
            } else {
                Err(error(i))
            }
        })
        .collect()
}

/// `[fork]`: how the robot works a port with the fork on its lift. Heights are in
/// mm, the port's from the floor at its contact node to its load surface.
///
/// A pick comes in `under_mm` below the load surface and lifts the payload to
/// `over_mm` above it; a drop comes in `over_mm` above and sets the payload down
/// to `under_mm` below, so the fork comes out free. The lift moves toward the
/// height it comes in at from the start of the drive in, and must stand there
/// once the robot is within the contact node's arrival radius: short of it there,
/// the robot stops where it stands under `LIFT_HEIGHT_NOT_REACHED`. See ADR-094.
///
/// ```toml
/// [fork]
/// lowered_mm = 80        # the fork's top above the floor at the lift's down end-stop
/// raised_mm = 1580       # and at its up end-stop
/// under_mm = 30
/// over_mm = 50
/// tolerance_mm = 4       # a height this close counts as reached
/// leave_within_mm = 0    # leave the entry node only this close to the height to come in at
/// wait_s = 30            # how long the robot waits at the entry node for that
/// ```
///
/// Without `leave_within_mm` the robot leaves the entry node at once and the lift
/// rises on the way in; 0 has it reach the height first. A lift not that close by
/// `wait_s` stops the robot at the entry node under the same alarm.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForkSection {
    pub lowered_mm: i32,
    pub raised_mm: i32,
    pub under_mm: i32,
    pub over_mm: i32,
    pub tolerance_mm: i32,
    #[serde(default)]
    pub leave_within_mm: Option<i32>,
    pub wait_s: f64,
}

/// `[precise_drive]`: how the robot drives a leg with a held heading: the turn
/// before entering, the slow approach and the stop. Every value is optional; the
/// defaults are starting points to measure each model against. See ADR-089.
///
/// ```toml
/// [precise_drive]
/// align_rad = 0.0087       # turn before a precise leg until this close to its heading
/// depart_rad = 0.087       # before any other, or leave without a turn, this close
/// approach_zone_m = 0.25   # slow down this far from a precise leg's end
/// creep_mps = 0.05         # to this speed
/// settle_mps = 0.01        # and no slower
/// stop_m = 0.002           # stop this close to the end
/// node_stop_m = 0.01       # stand this close to a node's centre to turn or end there
/// line_gain = 1.0          # how fast the robot closes on the leg's line, 1/s
/// ```
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreciseDriveSection {
    pub align_rad: Option<f64>,
    pub depart_rad: Option<f64>,
    pub approach_zone_m: Option<f64>,
    pub creep_mps: Option<f64>,
    pub settle_mps: Option<f64>,
    pub stop_m: Option<f64>,
    pub node_stop_m: Option<f64>,
    pub arrive_offset_m: Option<f64>,
    pub line_gain: Option<f64>,
}

/// `[curve_drive]`: how the robot drives a link drawn as a curve. A model without
/// it drives none, and a path along one is refused. See ADR-096.
///
/// ```toml
/// [curve_drive]
/// lateral_accel_mps2 = 0.5   # a bend of curvature k at no more than √(0.5 / k) m/s
/// join_offset_m = 0.01       # how far inside a join the robot may run as it turns in
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveDriveSection {
    /// The lateral acceleration the robot drives its bends at, empty (m/s²). A
    /// payload's profile may narrow it, never widen it.
    pub lateral_accel_mps2: f64,
    /// How far inside a bend the robot may run where its curvature changes at a
    /// join, as it turns in ahead of it (m). Absent takes the default.
    #[serde(default)]
    pub join_offset_m: Option<f64>,
}

/// `[docking]`: the model's own docking tolerance. A port's tolerance wins over it;
/// with neither, a docking is not judged.
///
/// ```toml
/// [docking]
/// tolerance_m = 0.01
/// tolerance_rad = 0.02
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockingSection {
    /// Distance from the docking position, in metres.
    pub tolerance_m: f64,
    /// Heading difference from the docking heading, in radians.
    pub tolerance_rad: f64,
}

/// `[battery_temperature]`: the cell temperatures the alarms are raised at. The derate
/// of the drive and what the fleet is told follow them. The battery's own protection is
/// apart: raising these does not raise the temperature it cuts out at.
///
/// ```toml
/// [battery_temperature]
/// warning_c = 50
/// danger_c = 55
/// emergency_c = 60
/// low_c = -10
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatteryTemperatureSection {
    /// At or above this the warning is raised, °C.
    pub warning_c: Option<f64>,
    /// At or above this the danger is raised, °C.
    pub danger_c: Option<f64>,
    /// At or above this the emergency is raised, °C.
    pub emergency_c: Option<f64>,
    /// At or below this the emergency is raised, °C.
    pub low_c: Option<f64>,
}

/// `[start_warning]`: how long a standstill calls for the warning before an automatic
/// start, and how long the robot warns and holds still.
///
/// ```toml
/// [start_warning]
/// standstill_s = 10.0
/// warning_s = 2.0
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartWarningSection {
    /// A standstill longer than this, in seconds, is warned before the start.
    pub standstill_s: Option<f64>,
    /// How long the robot warns before it starts, in seconds; 0 gives no warning.
    pub warning_s: Option<f64>,
}

/// `[safety_fields]`: which field set each situation selects, the speed each set is
/// drawn for, and the physics that checks every set's protective field stops the robot
/// in time. See ADR-079.
///
/// ```toml
/// [safety_fields]
/// speed_guard = "software"
/// fast_above_mps = 0.8
///
/// [safety_fields.sizing]
/// reaction_s = 0.3
/// brake_decel_mps2 = 1.0
/// supplement_m = 0.15
/// obstacle_speed_mps = 0.0
/// warning_reaction_s = 0.15
/// normal_decel_mps2 = 0.5
/// creep_speed_mps = 0.3
/// min_band_m = 0.3
/// max_reach_m = 10.0
/// max_warnings = 10
///
/// [[safety_fields.sets]]
/// id = 1
/// max_speed_mps = 0.8
/// protective_m = 0.75
/// situations = ["forward"]
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SafetyFieldsSection {
    /// Who holds the robot to its set's top speed: `"software"`, or
    /// `"safety_controller"` when a safety controller monitors the encoders and cuts the
    /// drive itself. Required: it follows from the model's safety sensors.
    pub speed_guard: SpeedGuard,
    /// Forward speed above which `forward_fast` applies, m/s. Above it the robot drives in
    /// the slowest `forward_fast` set whose top speed covers its speed.
    pub fast_above_mps: Option<f64>,
    /// Turn rate above which forward motion is `curve_left` / `curve_right`, rad/s.
    pub curve_above_radps: Option<f64>,
    /// How long the scanner may take to confirm a selected set before the robot pauses.
    pub confirm_timeout_ms: Option<u64>,
    /// The robot's and the scanner's physics. Required: a set is only accepted once its
    /// protective field is shown to stop the robot in time.
    pub sizing: SizingSection,
    pub sets: Vec<FieldSetSection>,
}

/// `[safety_fields.sizing]`. Every value is measured on the model or read from the
/// scanner's documentation; none but the jerk and the acceleration that goes with it
/// has a default.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SizingSection {
    /// From a breach to the brakes acting, s.
    pub reaction_s: f64,
    /// Full braking guaranteed in the worst case, m/s².
    pub brake_decel_mps2: f64,
    /// Scanner tolerance, reflection supplement and margin, m.
    pub supplement_m: f64,
    /// How fast an obstacle may close in on the robot, m/s; 0 for a standing one.
    pub obstacle_speed_mps: f64,
    /// From a warning-field breach to the drive slowing, s.
    pub warning_reaction_s: f64,
    /// The lowest normal deceleration, regeneration limits included, m/s².
    pub normal_decel_mps2: f64,
    /// The lowest jerk the normal slowing may be held to, m/s³. The one value with a
    /// default: left out, the warning fields are drawn for a robot that slows as a
    /// trapezoid, and a robot that slows under a jerk is held to the speeds they still
    /// slow it from.
    #[serde(default)]
    pub normal_jerk_mps3: Option<f64>,
    /// The highest acceleration the robot speeds up at, m/s²: required with the jerk,
    /// since a robot still speeding up when a warning field is breached first lets its
    /// acceleration die away at the jerk.
    #[serde(default)]
    pub speeding_accel_mps2: Option<f64>,
    /// The speed inside the nearest warning field, m/s.
    pub creep_speed_mps: f64,
    /// The narrowest warning band worth drawing, m.
    pub min_band_m: f64,
    /// The farthest the scanner draws a warning field, m.
    pub max_reach_m: f64,
    /// Warning fields per set the scanner offers.
    pub max_warnings: u8,
}

impl From<SizingSection> for FieldSizing {
    fn from(s: SizingSection) -> Self {
        Self {
            reaction_s: s.reaction_s,
            brake_decel: s.brake_decel_mps2,
            supplement_m: s.supplement_m,
            obstacle_speed: s.obstacle_speed_mps,
            warning_reaction_s: s.warning_reaction_s,
            normal_decel: s.normal_decel_mps2,
            normal_jerk: s.normal_jerk_mps3.unwrap_or(f64::INFINITY),
            speeding_accel: s.speeding_accel_mps2.unwrap_or(0.0),
            creep_speed: s.creep_speed_mps,
            min_band_m: s.min_band_m,
            max_reach_m: s.max_reach_m,
            max_warnings: s.max_warnings,
        }
    }
}

/// One `[[safety_fields.sets]]` entry.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldSetSection {
    /// The set number the scanner knows.
    pub id: u8,
    /// The fastest ground speed this set's fields are drawn for, m/s. Zero allows no
    /// motion at all, a turn on the spot included: a set serving `rotate` needs more.
    pub max_speed_mps: f64,
    /// The protective field drawn in the scanner for this set, along the travel
    /// direction, m.
    pub protective_m: f64,
    /// `standing`, `forward`, `forward_fast`, `curve_left`, `curve_right`, `reverse`,
    /// `rotate`, `sideways`. `forward_fast` may be given to several sets of different top
    /// speeds, the forward ladder the robot steps up and down as its speed changes, so the
    /// protective field shortens as the robot slows (ADR-079 Am.15); every other
    /// situation to one set.
    #[serde(default)]
    pub situations: Vec<String>,
}

/// `[simulation]`: a simulated robot.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationSection {
    pub level: SimulationLevel,
    /// Where the simulated robot stands when it starts; the origin when absent.
    /// A robot that starts off the layout's graph plans no route the fleet gives
    /// it, so a simulated site sets the node it starts on.
    #[serde(default)]
    pub start: Option<StartPose>,
    /// A steering wheel the simulated drive fails, for drilling the steering
    /// check after a charge; every wheel steers as asked when absent.
    #[serde(default)]
    pub steer_fault: Option<SteerFaultSection>,
}

/// `[simulation.steer_fault]`: how one steering wheel of a simulated drive fails.
/// A drive fitted in place of the simulated one is not touched.
///
/// ```toml
/// [simulation.steer_fault]
/// wheel = 1             # 0 = front, 1 = rear (double steer)
/// fault = "reversed"    # reversed | encoder_reversed | stuck
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteerFaultSection {
    pub wheel: usize,
    pub fault: SteerFaultKind,
}

/// The ways a `[simulation.steer_fault]` wheel fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteerFaultKind {
    /// It turns the other way, its encoder reading where it turned.
    Reversed,
    /// It turns the other way and its encoder reads it as turned the way asked:
    /// only the steering switches tell.
    EncoderReversed,
    /// It does not turn.
    Stuck,
}

impl SteerFaultSection {
    /// The wheel and the fault as the drive takes them.
    #[must_use]
    pub fn fault(&self) -> (usize, probe_robot::drive::SteerFault) {
        use probe_robot::drive::SteerFault;
        let fault = match self.fault {
            SteerFaultKind::Reversed => SteerFault::Reversed,
            SteerFaultKind::EncoderReversed => SteerFault::EncoderReversed,
            SteerFaultKind::Stuck => SteerFault::Stuck,
        };
        (self.wheel, fault)
    }
}

/// A pose in the layout's frame: metres, and radians counter-clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartPose {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub theta: f64,
}

/// How far down a simulated robot is simulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SimulationLevel {
    /// The localization itself is simulated: the pose comes from the simulated
    /// motion and is always found. The configured algorithm does not run.
    Localization,
    /// The sensors are simulated and the configured localization algorithm runs on
    /// them.
    Sensor,
}

/// One code's override. Absent fields keep the catalog value.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlarmOverride {
    pub grade: Option<AlarmGrade>,
    pub debounce_ms: Option<u32>,
    /// How a pausing code brings the robot to rest: `"decelerate"` or `"immediate"`.
    pub stop: Option<StopMode>,
    /// How long a pausing code must stay clear before the robot moves on.
    pub resume_hold_ms: Option<u32>,
    /// A speed factor in `(0, 1]` applied when stricter than the grade's.
    pub slow_factor: Option<f64>,
    /// Whether the robot refuses new work while this code is raised, where the default
    /// from its grade (from `Danger` up) does not fit (ADR-079 Amendment 8).
    pub blocks_work: Option<bool>,
}

impl ModelConfig {
    /// The transfer devices the robot carries, each with the slot it works: none
    /// named for `[attachment]`, which is the whole deck of a robot that carries one
    /// payload.
    pub fn transfer_devices(&self) -> impl Iterator<Item = (Option<&str>, &AttachmentSection)> {
        let one = self.attachment.iter().map(|device| (None, device));
        let deck = self.deck.iter();
        one.chain(deck.map(|slot| (Some(slot.slot.as_str()), &slot.attachment)))
    }

    /// Rejects a deck beside `[attachment]`, and slots or devices two of which share
    /// an id: a payload sent to one could go to the other.
    fn check_deck(&self) -> Result<(), ConfigError> {
        if self.deck.is_empty() {
            return Ok(());
        }
        if self.attachment.is_some() {
            return Err(ConfigError::Deck(
                "a model says its transfer devices here or as [attachment], not both".into(),
            ));
        }
        let (mut slots, mut devices) = (BTreeSet::new(), BTreeSet::new());
        for DeckSection { slot, attachment } in &self.deck {
            if slot.trim().is_empty() {
                return Err(ConfigError::Deck("a slot has no id".into()));
            }
            if !slots.insert(slot) {
                return Err(ConfigError::Deck(format!("two slots are `{slot}`")));
            }
            if !devices.insert(&attachment.id) {
                let id = &attachment.id;
                return Err(ConfigError::Deck(format!("two devices are `{id}`")));
            }
        }
        Ok(())
    }

    /// Parses a `ModelConfig` from a TOML string.
    ///
    /// # Errors
    /// Returns [`ConfigError::Parse`] if the TOML is malformed or does not
    /// match the schema.
    pub fn from_toml_str(s: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(s).map_err(|e| ConfigError::Parse(e.to_string()))?;
        config.self_test.check()?;
        config.check_deck()?;
        if let Some(checks) = &config.behavior_check {
            checks.check()?;
            if checks.steer.is_some() || checks.after_charge.contains(&AfterChargeCheck::Steer) {
                config.fitting_steer_check()?;
            }
        }
        if let Some(fault) = config.simulation.and_then(|s| s.steer_fault) {
            let (model, _) = config.kinematics()?;
            if fault.wheel >= probe_robot::drive::steering_wheels(model) {
                return Err(ConfigError::SteerFault(
                    "wheel must be one the drive steers: 0 for a single steer, 0 or 1 for a double",
                ));
            }
        }
        config.long_press_ms()?;
        // A misspelt code must stop the start, not silently keep the default.
        config.alarm_table()?;
        config.field_sets()?;
        config.battery_temperature()?;
        config.first_pose_timeout()?;
        Ok(config)
    }

    /// The safety scanner's field sets, `None` for a model without `[safety_fields]`.
    ///
    /// # Errors
    /// [`ConfigError::UnknownSituation`] for a situation name there is none of;
    /// [`ConfigError::FieldSets`] when the sets do not cover every situation, repeat a
    /// set or situation, miss a threshold, or a set is faster than its protective field
    /// stops in time.
    pub fn field_sets(&self) -> Result<Option<FieldSetConfig>, ConfigError> {
        let Some(section) = &self.safety_fields else {
            return Ok(None);
        };
        let specs = section
            .sets
            .iter()
            .map(|set| {
                let situations = set
                    .situations
                    .iter()
                    .map(|name| {
                        Situation::from_name(name)
                            .ok_or_else(|| ConfigError::UnknownSituation(name.clone()))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(FieldSetSpec {
                    set: FieldSet {
                        id: set.id,
                        max_speed: set.max_speed_mps,
                    },
                    situations,
                    protective_m: Some(set.protective_m),
                })
            })
            .collect::<Result<Vec<_>, ConfigError>>()?;
        Ok(Some(
            FieldSetConfig::new(
                &specs,
                section.fast_above_mps,
                section.curve_above_radps,
                section.confirm_timeout_ms,
            )?
            .sized(&FieldSizing::from(section.sizing))?
            .guarded_by(section.speed_guard),
        ))
    }

    /// How long a press of the reset button asks for a system reset, in ms: the model's
    /// `[system_panel] long_press_s`, else 10 s.
    ///
    /// # Errors
    /// [`ConfigError::LongPress`] for a time that is not from 1 to 60 seconds.
    pub fn long_press_ms(&self) -> Result<u64, ConfigError> {
        let default = crate::control_thread::SystemResetConfig::default().long_press_ms;
        match self.system_panel.as_ref().and_then(|s| s.long_press_s) {
            None => Ok(default),
            // Lossless: at most 60 000 ms, a whole number after rounding.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Some(s) if (1.0..=60.0).contains(&s) => Ok((s * 1000.0).round() as u64),
            Some(_) => Err(ConfigError::LongPress),
        }
    }

    /// How this robot checks its steering when it is asked to.
    ///
    /// # Errors
    /// [`ConfigError::BehaviorCheck`] when the check does not fit the drive: it has no
    /// steering wheel, or the check turns one past its limit. The drive's own errors
    /// when `[drive]` does not parse.
    pub fn fitting_steer_check(
        &self,
    ) -> Result<probe_robot::steer_check::SteerCheckSpec, ConfigError> {
        let spec = self
            .behavior_check
            .as_ref()
            .map_or_else(Default::default, BehaviorCheckSection::steer_spec);
        let (model, _) = self.kinematics()?;
        spec.check(
            probe_robot::drive::steering_wheels(model),
            self.max_steer_angle()?,
        )
        .map_err(ConfigError::BehaviorCheck)?;
        Ok(spec)
    }

    /// How long start-up looks for the first pose before it raises an alarm; `None`
    /// takes the localization algorithm's own time.
    ///
    /// # Errors
    /// [`ConfigError::FirstPoseTimeout`] for a time below 0, or none a [`Duration`] holds.
    ///
    /// [`Duration`]: std::time::Duration
    pub fn first_pose_timeout(&self) -> Result<Option<std::time::Duration>, ConfigError> {
        self.algorithms
            .localization
            .initial_pose_timeout_s
            .map(|s| {
                std::time::Duration::try_from_secs_f64(s).map_err(|_| ConfigError::FirstPoseTimeout)
            })
            .transpose()
    }

    /// The cell temperatures the battery is judged by, the defaults standing in for any
    /// left out.
    ///
    /// # Errors
    /// [`ConfigError::BatteryTemperature`] when the four are not in order or one is no
    /// temperature a battery has ([`BatteryTemperatureLimits::new`]).
    pub fn battery_temperature(&self) -> Result<BatteryTemperatureLimits, ConfigError> {
        let defaults = BatteryTemperatureLimits::DEFAULT;
        let Some(section) = &self.battery_temperature else {
            return Ok(defaults);
        };
        BatteryTemperatureLimits::new(
            section.warning_c.unwrap_or(defaults.warning_c()),
            section.danger_c.unwrap_or(defaults.danger_c()),
            section.emergency_c.unwrap_or(defaults.emergency_c()),
            section.low_c.unwrap_or(defaults.low_c()),
        )
        .map_err(ConfigError::BatteryTemperature)
    }

    /// How long the robot is blocked before that alarm rises to a danger, ms.
    #[must_use]
    pub fn blocked_danger_ms(&self) -> u32 {
        self.blocked_danger_ms
            .unwrap_or(probe_robot::blocked::DEFAULT_BLOCKED_DANGER_MS)
    }

    /// What the real-time loops judge this model's robot by.
    ///
    /// # Errors
    /// Those of [`alarm_table`](Self::alarm_table) and
    /// [`battery_temperature`](Self::battery_temperature).
    pub fn judged_by(&self) -> Result<JudgedBy, ConfigError> {
        Ok(JudgedBy {
            alarm_table: self.alarm_table()?,
            battery_temperature: self.battery_temperature()?,
            brakes_without_regen: self.brakes_without_regen(),
        })
    }

    /// The start warning's times, the defaults standing in for any left out.
    ///
    /// # Errors
    /// [`ConfigError::StartWarning`] when a time is negative, not a number, or longer
    /// than an hour.
    pub fn start_warning(&self) -> Result<StartWarningConfig, ConfigError> {
        let defaults = StartWarningConfig::default();
        let Some(section) = &self.start_warning else {
            return Ok(defaults);
        };
        let ms = |key: &'static str, secs: Option<f64>, default: u64| match secs {
            None => Ok(default),
            // Lossless: at most 3.6e6 ms, a whole number after rounding.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Some(s) if (0.0..=3600.0).contains(&s) => Ok((s * 1000.0).round() as u64),
            Some(_) => Err(ConfigError::StartWarning(key)),
        };
        Ok(StartWarningConfig {
            standstill_ms: ms("standstill_s", section.standstill_s, defaults.standstill_ms)?,
            warning_ms: ms("warning_s", section.warning_s, defaults.warning_ms)?,
        })
    }

    /// The drive's kinematics and wheelbase (m): `[drive]`, or a differential drive
    /// with a 0.5 m wheelbase.
    ///
    /// # Errors
    /// [`ConfigError::Wheelbase`] for a wheelbase that is not a positive, finite
    /// number.
    pub fn kinematics(&self) -> Result<(KinematicsModel, f64), ConfigError> {
        const WHEELBASE_M: f64 = 0.5;
        let Some(drive) = &self.drive else {
            return Ok((KinematicsModel::Differential, WHEELBASE_M));
        };
        match drive.wheelbase_m {
            None => Ok((drive.kinematics, WHEELBASE_M)),
            Some(w) if w.is_finite() && w > 0.0 => Ok((drive.kinematics, w)),
            Some(_) => Err(ConfigError::Wheelbase),
        }
    }

    /// Whether the drive slows the robot without feeding the pack: `[drive]
    /// brakes_without_regen`, or `false` when left out.
    #[must_use]
    pub fn brakes_without_regen(&self) -> bool {
        self.drive.as_ref().is_some_and(|d| d.brakes_without_regen)
    }

    /// How far a single-steer wheel steers either way, rad: `[drive]
    /// max_steer_deg`, or 45° when left out.
    ///
    /// # Errors
    /// [`ConfigError::SteerAngle`] for a limit that is not from 1 to 180 degrees,
    /// [`ConfigError::CornersNeedCurves`] for a single-steer drive steering under
    /// 90° with no `[curve_drive]`.
    pub fn max_steer_angle(&self) -> Result<f64, ConfigError> {
        let angle = match self.drive.as_ref().and_then(|d| d.max_steer_deg) {
            None => probe_robot::motor::DEFAULT_MAX_STEER_RAD,
            Some(deg) if (1.0..=180.0).contains(&deg) => deg.to_radians(),
            Some(_) => return Err(ConfigError::SteerAngle),
        };
        let (model, wheelbase) = self.kinematics()?;
        if self.curve_drive.is_none()
            && probe_robot::kinematics::corner_radius(model, wheelbase, angle).is_some()
        {
            return Err(ConfigError::CornersNeedCurves);
        }
        Ok(angle)
    }

    /// The faces the robot's transfer devices work through: `[[transfer_sides]]`,
    /// in order.
    ///
    /// # Errors
    /// [`ConfigError::TransferSide`] for an entry whose angle is not a number.
    pub fn transfer_sides(&self) -> Result<Vec<TransferSide>, ConfigError> {
        faces(&self.transfer_sides, ConfigError::TransferSide)
    }

    /// The faces the robot's charge contacts sit on: `[[charge_sides]]`, in order.
    ///
    /// # Errors
    /// [`ConfigError::ChargeSide`] for an entry whose angle is not a number.
    pub fn charge_sides(&self) -> Result<Vec<TransferSide>, ConfigError> {
        faces(&self.charge_sides, ConfigError::ChargeSide)
    }

    /// How this model drives a leg with a held heading: `[precise_drive]`, the
    /// defaults standing in for any value left out, and its curves from
    /// `[curve_drive]`.
    ///
    /// # Errors
    /// [`ConfigError::PreciseDrive`] for a value that is not a positive, finite
    /// number, an alignment wider than the departure tolerance, or a settle speed
    /// above the creep speed; [`ConfigError::CurveDrive`] for a `[curve_drive]`
    /// value that is not a positive, finite number.
    pub fn leg_tuning(&self) -> Result<LegTuning, ConfigError> {
        let positive = |value: f64, key: &'static str| {
            if value.is_finite() && value > 0.0 {
                Ok(value)
            } else {
                Err(ConfigError::CurveDrive(key))
            }
        };
        let base = LegTuning::default();
        let (curve_lateral_accel, join_offset_m) = match &self.curve_drive {
            None => (None, base.join_offset_m),
            Some(section) => (
                Some(positive(section.lateral_accel_mps2, "lateral_accel_mps2")?),
                section
                    .join_offset_m
                    .map_or(Ok(base.join_offset_m), |v| positive(v, "join_offset_m"))?,
            ),
        };
        let defaults = LegTuning {
            curve_lateral_accel,
            join_offset_m,
            ..base
        };
        let Some(section) = &self.precise_drive else {
            return Ok(defaults);
        };
        let positive = |value: Option<f64>, default: f64, error: &'static str| match value {
            None => Ok(default),
            Some(v) if v.is_finite() && v > 0.0 => Ok(v),
            Some(_) => Err(ConfigError::PreciseDrive(error)),
        };
        let tuning = LegTuning {
            align_rad: positive(
                section.align_rad,
                defaults.align_rad,
                "align_rad must be a positive number",
            )?,
            depart_rad: positive(
                section.depart_rad,
                defaults.depart_rad,
                "depart_rad must be a positive number",
            )?,
            approach_zone_m: positive(
                section.approach_zone_m,
                defaults.approach_zone_m,
                "approach_zone_m must be a positive number",
            )?,
            creep_mps: positive(
                section.creep_mps,
                defaults.creep_mps,
                "creep_mps must be a positive number",
            )?,
            settle_mps: positive(
                section.settle_mps,
                defaults.settle_mps,
                "settle_mps must be a positive number",
            )?,
            stop_m: positive(
                section.stop_m,
                defaults.stop_m,
                "stop_m must be a positive number",
            )?,
            node_stop_m: positive(
                section.node_stop_m,
                defaults.node_stop_m,
                "node_stop_m must be a positive number",
            )?,
            arrive_offset_m: positive(
                section.arrive_offset_m,
                defaults.arrive_offset_m,
                "arrive_offset_m must be a positive number",
            )?,
            line_gain: positive(
                section.line_gain,
                defaults.line_gain,
                "line_gain must be a positive number",
            )?,
            // The fleet sets them from the robot model in the Solution.
            deviation: None,
            curve_lateral_accel,
            join_offset_m,
        };
        if tuning.align_rad > tuning.depart_rad {
            return Err(ConfigError::PreciseDrive(
                "align_rad must not exceed depart_rad",
            ));
        }
        if tuning.settle_mps > tuning.creep_mps {
            return Err(ConfigError::PreciseDrive(
                "settle_mps must not exceed creep_mps",
            ));
        }
        if tuning.node_stop_m > probe_robot::path_follower::NODE_PRECISE_M {
            return Err(ConfigError::PreciseDrive(
                "node_stop_m must not exceed the precise position on a node, 0.05 m",
            ));
        }
        Ok(tuning)
    }

    /// The model's docking tolerance from `[docking]`, or `None` without one.
    ///
    /// # Errors
    /// [`ConfigError::Docking`] for a tolerance that is not a positive, finite number.
    pub fn dock_tolerance(
        &self,
    ) -> Result<Option<probe_fleet_interface::equipment::DockTolerance>, ConfigError> {
        let Some(section) = &self.docking else {
            return Ok(None);
        };
        let positive = |key: &'static str, value: f64| {
            if value.is_finite() && value > 0.0 {
                Ok(value)
            } else {
                Err(ConfigError::Docking(key))
            }
        };
        Ok(Some(probe_fleet_interface::equipment::DockTolerance {
            position_m: positive("tolerance_m", section.tolerance_m)?,
            heading_rad: positive("tolerance_rad", section.tolerance_rad)?,
        }))
    }

    /// The model's `[fork]`, or `None` without one.
    ///
    /// # Errors
    /// [`ConfigError::Fork`] for a negative height or margin, a raised height not
    /// above the lowered one, a tolerance that is
    /// not positive, or a wait that is not a positive number of seconds up to an
    /// hour.
    pub fn fork(&self) -> Result<Option<ForkSection>, ConfigError> {
        let Some(fork) = &self.fork else {
            return Ok(None);
        };
        if fork.lowered_mm < 0 {
            return Err(ConfigError::Fork("lowered_mm must be at least 0"));
        }
        if fork.raised_mm <= fork.lowered_mm {
            return Err(ConfigError::Fork("raised_mm must be above lowered_mm"));
        }
        if fork.under_mm < 0 || fork.over_mm < 0 {
            return Err(ConfigError::Fork("under_mm and over_mm must be at least 0"));
        }
        if fork.tolerance_mm <= 0 {
            return Err(ConfigError::Fork("tolerance_mm must be positive"));
        }
        if fork.leave_within_mm.is_some_and(|mm| mm < 0) {
            return Err(ConfigError::Fork("leave_within_mm must be at least 0"));
        }
        if !(fork.wait_s.is_finite() && fork.wait_s > 0.0 && fork.wait_s <= 3600.0) {
            return Err(ConfigError::Fork(
                "wait_s must be a number of seconds above 0, up to 3600",
            ));
        }
        Ok(Some(fork.clone()))
    }

    /// The alarm table this model grades by: catalog defaults plus `[alarms]`.
    ///
    /// # Errors
    /// [`ConfigError::UnknownAlarm`] for a code the catalog does not have;
    /// [`ConfigError::StopDebounced`] for a debounce on a code that stops the robot;
    /// [`ConfigError::StopLowered`] for a lower grade on a code the catalog stops for;
    /// [`ConfigError::StopAttribute`] for a stop mode, resume hold or slow factor on a
    /// code that stops the robot; [`ConfigError::SlowFactor`] for a factor outside `(0, 1]`;
    /// [`ConfigError::StopAdmitsWork`] for letting new work in under a code that stops the
    /// robot.
    pub fn alarm_table(&self) -> Result<AlarmTable, ConfigError> {
        let catalog = AlarmTable::catalog();
        // A model that refuses work until the brake release test has run refuses it
        // while that is unconfirmed; an override of its own still wins.
        let base = if self.self_test.block_work_until_tested {
            catalog.with_blocks_work(probe_robot::alarm::codes::BRAKE_REENGAGE_UNCONFIRMED, true)
        } else {
            catalog
        };
        let base = match self.alarm_resume_hold_ms {
            None => base,
            Some(ms) => CATALOG.iter().fold(base, |table, spec| {
                table.with_resume_hold(spec.code, resume_hold(spec.code, None, ms))
            }),
        };
        self.alarms.iter().try_fold(base, |table, (name, over)| {
            let code = AlarmCode::from_name(name)
                .ok_or_else(|| ConfigError::UnknownAlarm(name.clone()))?;
            let table = match over.grade {
                Some(grade) if AlarmTable::lowers_a_stop(code, grade) => {
                    return Err(ConfigError::StopLowered(name.clone()));
                }
                Some(grade) => table.with_grade(code, grade),
                None => table,
            };
            let mut table = match over.debounce_ms {
                Some(ms) if ms > 0 && table.stops(code) => {
                    return Err(ConfigError::StopDebounced(name.clone()));
                }
                Some(ms) => table.with_debounce(code, ms),
                None => table,
            };
            let attributes =
                over.stop.is_some() || over.resume_hold_ms.is_some() || over.slow_factor.is_some();
            if attributes && table.stops(code) {
                return Err(ConfigError::StopAttribute(name.clone()));
            }
            if let Some(mode) = over.stop {
                table = table.with_stop_mode(code, mode);
            }
            if let Some(ms) = over.resume_hold_ms {
                table = table.with_resume_hold(code, ms);
            }
            if let Some(factor) = over.slow_factor {
                if !(factor > 0.0 && factor <= 1.0) {
                    return Err(ConfigError::SlowFactor(name.clone()));
                }
                table = table.with_slow_factor(code, factor);
            }
            match over.blocks_work {
                Some(false) if table.stops(code) => {
                    return Err(ConfigError::StopAdmitsWork(name.clone()));
                }
                Some(blocks) => table = table.with_blocks_work(code, blocks),
                None => {}
            }
            Ok(table)
        })
    }
}

/// How long `code` must stay clear before the robot moves on where every pausing code is
/// to hold `common`, ms, and the model's file says `own` of this one. The safety sensors'
/// and the brake's codes hold no shorter than their own.
pub(crate) fn resume_hold(code: AlarmCode, own: Option<u32>, common: u32) -> u32 {
    if is_safety_bound(code) {
        common.max(own.unwrap_or(DEFAULT_RESUME_HOLD_MS))
    } else {
        common
    }
}

/// Robot-level settings.
#[derive(Debug, Clone, Deserialize)]
pub struct RobotSection {
    /// Model identifier (diagnostics / logging).
    pub name: String,
    /// Control thread tick interval (ms). Default: 20.
    #[serde(default = "default_control_interval_ms")]
    pub control_interval_ms: u64,
}

fn default_control_interval_ms() -> u64 {
    20
}

/// Algorithm strategy selections.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AlgorithmsSection {
    /// Localization strategy.
    #[serde(default)]
    pub localization: AlgoChoice,
    /// Navigation strategy.
    #[serde(default)]
    pub navigation: AlgoChoice,
    /// Perception strategy.
    #[serde(default)]
    pub perception: AlgoChoice,
}

/// A single algorithm strategy selection.
#[derive(Debug, Clone, Deserialize)]
pub struct AlgoChoice {
    /// Plugin selector, e.g. `"reflector"`, `"mppi"`, `"traversal_grid"`,
    /// `"stub"`. Interpreted by the assembly layer's `AlgoFactory`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Provenance — `"builtin"` (compiled-in Rust), `"dynamic_lib"`, `"wasm"`,
    /// `"grpc"` (ADR-006 §1.1). Parsed but not interpreted yet: every selection
    /// is built in.
    #[serde(default)]
    pub source: Option<String>,
    /// Localization only: overrides the algorithm's own timeout for finding the first
    /// pose, in seconds (ADR-011).
    #[serde(default)]
    pub initial_pose_timeout_s: Option<f64>,
}

impl Default for AlgoChoice {
    /// A safe, dependency-free default: the `"stub"` strategy.
    fn default() -> Self {
        Self {
            kind: "stub".to_string(),
            source: None,
            initial_pose_timeout_s: None,
        }
    }
}

/// A device to assemble and hand to the `DeviceManager`.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceSection {
    /// Unique device id within this robot.
    pub id: String,
    /// Plugin selector, e.g. `"virtual_battery"` or `"virtual_safety_scanner"`.
    /// Interpreted by the assembly layer's `DeviceFactory`, which also decides from it
    /// which safety feed the device serves.
    #[serde(rename = "type")]
    pub kind: String,
    /// Device-kind-specific parameters (e.g. `initial_soc`, `rate_m_s`),
    /// interpreted by the factory. Any extra keys land here.
    #[serde(flatten, default)]
    pub params: BTreeMap<String, toml::Value>,
}

/// A Direct-Control attachment sub-runtime to attach.
#[derive(Debug, Clone, Deserialize)]
pub struct AttachmentSection {
    /// Unique attachment id.
    pub id: String,
    /// Plugin selector, e.g. `"virtual_lift"`. Interpreted by the factory.
    #[serde(rename = "type")]
    pub kind: String,
    /// `"direct"` (sub-runtime) or `"command"` (delegated). Default `"direct"`.
    #[serde(default = "default_control_mode")]
    pub control: String,
    /// Attachment-kind-specific parameters.
    #[serde(flatten, default)]
    pub params: BTreeMap<String, toml::Value>,
}

/// A slot of the payload deck, with the transfer device that works it.
#[derive(Debug, Clone, Deserialize)]
pub struct DeckSection {
    /// The slot's id in the robot model's payload deck, as the fleet names it.
    pub slot: String,
    /// The device, as `[attachment]` says one.
    #[serde(flatten)]
    pub attachment: AttachmentSection,
}

fn default_control_mode() -> String {
    "direct".to_string()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;

    /// A model with nothing to test at start-up.
    const NO_SELF_TEST: &str = "\n[self_test]\nbrake = \"none\"\nbrake_release_test = false\nmain_contactor = \"none\"\nlocalization_motion = \"none\"\n";

    /// Parses `toml` as a model that tests nothing at start-up.
    fn parse(toml: &str) -> Result<ModelConfig, ConfigError> {
        ModelConfig::from_toml_str(&format!("{toml}{NO_SELF_TEST}"))
    }

    #[test]
    fn every_model_says_what_it_tests_at_start_up() {
        let err = ModelConfig::from_toml_str("[robot]\nname = \"r\"\n").unwrap_err();
        assert!(err.to_string().contains("self_test"), "{err}");
        let cfg = parse("[robot]\nname = \"r\"\n").unwrap();
        assert_eq!(cfg.self_test.brake, BrakeTest::None);
        assert!(!cfg.self_test.block_work_until_tested);
    }

    /// A model with the slots `sections` says.
    fn with_deck(sections: &str) -> Result<ModelConfig, ConfigError> {
        parse(&format!("[robot]\nname = \"r\"\n{sections}"))
    }

    #[test]
    fn a_deck_names_each_slot_with_the_device_that_works_it() {
        let slot = |slot: &str, id: &str| {
            format!("[[deck]]\nslot = \"{slot}\"\nid = \"{id}\"\ntype = \"c\"\nms = 3\n")
        };
        let both = with_deck(&(slot("left", "c-1") + &slot("right", "c-2"))).unwrap();
        let devices: Vec<_> = both.transfer_devices().collect();
        let named = devices.iter().map(|(slot, device)| (*slot, &*device.id));
        assert!(named.eq([(Some("left"), "c-1"), (Some("right"), "c-2")]));
        assert_eq!(devices[0].1.params["ms"].as_integer(), Some(3));
        assert!(
            !devices[0].1.params.contains_key("slot"),
            "no word for the device"
        );

        let one = with_deck("[attachment]\nid = \"c-1\"\ntype = \"c\"\n").unwrap();
        assert!(one.transfer_devices().map(|(slot, _)| slot).eq([None]));

        for (sections, why) in [
            (slot("left", "c-1") + &slot("left", "c-2"), "two slots"),
            (slot("left", "c-1") + &slot("right", "c-1"), "two devices"),
            (slot(" ", "c-1"), "no id"),
            (
                slot("left", "c-1") + "[attachment]\nid = \"c-2\"\ntype = \"c\"\n",
                "not both",
            ),
        ] {
            let err = with_deck(&sections).unwrap_err().to_string();
            assert!(err.contains(why), "{err}");
        }
    }

    #[test]
    fn a_model_checks_its_behaviour_after_a_charge_only_as_it_says() {
        let none = parse(
            "[robot]
name = \"r\"
",
        )
        .unwrap();
        assert_eq!(none.behavior_check, None, "absent checks nothing");

        let every = parse(
            "[robot]
name = \"r\"
[behavior_check]
after_charge = [\"contactor\"]
",
        )
        .unwrap()
        .behavior_check
        .unwrap();
        assert!(every.checks_contactor());
        assert_eq!(every.every_charges, 1);
        assert!(every.due_after(Some(7)) && every.due_after(None));

        let third = parse(
            "[robot]
name = \"r\"
[behavior_check]
after_charge = [\"contactor\"]
every_charges = 3
",
        )
        .unwrap()
        .behavior_check
        .unwrap();
        let due: Vec<bool> = (1..=6).map(|n| third.due_after(Some(n))).collect();
        assert_eq!(due, [false, false, true, false, false, true]);
        assert!(third.due_after(None), "no count: after every charge");

        let empty = parse(
            "[robot]
name = \"r\"
[behavior_check]
",
        )
        .unwrap()
        .behavior_check
        .unwrap();
        assert!(!empty.checks_contactor());

        for bad in [
            "after_charge = [\"contactor\"]
every_charges = 0
",
            "after_charge = [\"brakes\"]
",
            "after_charges = [\"contactor\"]
",
        ] {
            let err = parse(&format!(
                "[robot]
name = \"r\"
[behavior_check]
{bad}"
            ))
            .unwrap_err();
            assert!(
                err.to_string().contains("every_charges") || matches!(err, ConfigError::Parse(_)),
                "{bad}: {err}"
            );
        }
    }

    /// A simulated model names a steering wheel its drive fails, and how; a wheel
    /// the drive does not steer, or a fault it does not know, is refused.
    #[test]
    fn a_simulated_steer_fault_names_a_wheel_the_drive_steers() {
        use probe_robot::drive::SteerFault;
        let faulty = |drive: &str, fault: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
[drive]
{drive}
[simulation]
level = \"localization\"
[simulation.steer_fault]
{fault}"
            ))
        };
        let double = "kinematics = \"DoubleSteer\"";
        let config = faulty(double, "wheel = 1\nfault = \"reversed\"").unwrap();
        let fault = config.simulation.and_then(|s| s.steer_fault).unwrap();
        assert_eq!(fault.fault(), (1, SteerFault::Reversed));
        for (kind, expected) in [
            ("encoder_reversed", SteerFault::EncoderReversed),
            ("stuck", SteerFault::Stuck),
        ] {
            let config = faulty(double, &format!("wheel = 0\nfault = \"{kind}\"")).unwrap();
            let fault = config.simulation.and_then(|s| s.steer_fault).unwrap();
            assert_eq!(fault.fault(), (0, expected));
        }

        for (drive, fault) in [
            (double, "wheel = 2\nfault = \"reversed\""),
            (
                "kinematics = \"SingleSteer\"\nmax_steer_deg = 90",
                "wheel = 1\nfault = \"reversed\"",
            ),
            (
                "kinematics = \"Differential\"",
                "wheel = 0\nfault = \"reversed\"",
            ),
        ] {
            let err = faulty(drive, fault).unwrap_err();
            assert!(matches!(err, ConfigError::SteerFault(_)), "{drive}: {err}");
        }
        assert!(matches!(
            faulty(double, "wheel = 0\nfault = \"loose\""),
            Err(ConfigError::Parse(_))
        ));
    }

    /// A steering model checks its steering as `[behavior_check.steer]` says, each
    /// value left out its default, with the switches it fits; a robot that cannot be
    /// checked so is refused.
    #[test]
    fn the_steering_check_comes_from_the_model_and_fits_its_steering() {
        use probe_robot::drive::{SteerSwitch, SwitchInput};
        use probe_robot::steer_check::SteerCheckSpec;
        let steering = |drive: &str, checks: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
[drive]
{drive}
[behavior_check]
{checks}"
            ))
        };
        let single = "kinematics = \"SingleSteer\"\nmax_steer_deg = 90";

        let plain = steering(single, "after_charge = [\"steer\"]\n").unwrap();
        let checks = plain.behavior_check.unwrap();
        assert_eq!(checks.steer_check(), Some(SteerCheckSpec::default()));
        assert!(!checks.checks_contactor());

        let tuned = steering(
            "kinematics = \"DoubleSteer\"",
            "after_charge = [\"contactor\", \"steer\"]
[behavior_check.steer]
sweep_deg = 15
move_ms = 2000
[[behavior_check.steer.switches]]
wheel = 1
input = \"negative\"
from_deg = -98
to_deg = -5
",
        )
        .unwrap();
        let spec = tuned.behavior_check.unwrap().steer_check().unwrap();
        assert!((spec.sweep_rad - 15.0_f64.to_radians()).abs() < 1e-12);
        assert_eq!(spec.move_ms, 2_000);
        assert_eq!(spec.settle_ms, SteerCheckSpec::default().settle_ms);
        assert_eq!(
            spec.switches,
            [SteerSwitch {
                steer: 1,
                input: SwitchInput::Negative,
                from_rad: (-98.0_f64).to_radians(),
                to_rad: (-5.0_f64).to_radians(),
            }]
        );

        for (drive, checks, says) in [
            (
                "kinematics = \"Differential\"",
                "after_charge = [\"steer\"]\n",
                "steering wheels",
            ),
            (
                single,
                "after_charge = [\"steer\"]\n[behavior_check.steer]\nsweep_deg = 100\n",
                "steering limit",
            ),
            (
                "kinematics = \"Differential\"",
                "after_charge = []\n[behavior_check.steer]\n",
                "steering wheels",
            ),
            (
                single,
                "after_charge = [\"steer\"]
[[behavior_check.steer.switches]]
wheel = 1
input = \"home\"
from_deg = -2
to_deg = 2
",
                "wheel",
            ),
        ] {
            let err = steering(drive, checks).unwrap_err();
            assert!(err.to_string().contains(says), "{checks}: {err}");
        }
        let off = steering(
            single,
            "after_charge = []\n[behavior_check.steer]\nsweep_deg = 5\n",
        )
        .expect("the switches are the drive's, whether or not it checks");
        assert_eq!(off.behavior_check.as_ref().unwrap().steer_check(), None);
        assert!((off.fitting_steer_check().unwrap().sweep_rad - 5_f64.to_radians()).abs() < 1e-9);
    }

    #[test]
    fn the_long_press_is_the_models_own_or_ten_seconds() {
        let at = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
        };
        assert_eq!(at("").unwrap().long_press_ms().unwrap(), 10_000);
        assert_eq!(
            at("[system_panel]
long_press_s = 5
")
            .unwrap()
            .long_press_ms()
            .unwrap(),
            5_000
        );
        for bad in ["0.5", "61", "-1"] {
            assert!(
                matches!(
                    at(&format!(
                        "[system_panel]
long_press_s = {bad}
"
                    )),
                    Err(ConfigError::LongPress)
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_misspelt_section_stops_the_load() {
        let err = parse("[robot]\nname = \"r\"\n[self_tset]\nbrake = \"none\"\n").unwrap_err();
        assert!(err.to_string().contains("self_tset"), "{err}");
    }

    #[test]
    fn a_step_this_build_cannot_carry_out_is_refused_not_skipped() {
        let with = |key: &str, value: &str| {
            let section = NO_SELF_TEST
                .lines()
                .map(|line| {
                    if line.starts_with(&format!("{key} =")) {
                        format!("{key} = {value}")
                    } else {
                        line.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            ModelConfig::from_toml_str(&format!("[robot]\nname = \"r\"\n{section}\n"))
        };
        for (key, value) in [
            ("brake", "\"holding_torque\""),
            ("brake_release_test", "true"),
            ("localization_motion", "\"rotate_in_place\""),
        ] {
            assert!(
                matches!(with(key, value), Err(ConfigError::SelfTest(_))),
                "{key} = {value}"
            );
        }
        assert!(with("main_contactor", "\"plc\"").is_ok());
        assert!(
            with("brake", "\"feedback\"").is_ok(),
            "the release switches are read"
        );
        let reclose = ModelConfig::from_toml_str(&format!(
            "[robot]\nname = \"r\"\n{NO_SELF_TEST}main_contactor_reclose = \"plc_auto\"\n"
        ));
        assert!(matches!(reclose, Err(ConfigError::SelfTest(_))));
    }

    #[test]
    fn an_open_request_of_the_main_contactor_needs_how_it_closes_again() {
        let with = |keys: &str| {
            ModelConfig::from_toml_str(&format!(
                "[robot]\nname = \"r\"\n[self_test]\nbrake = \"none\"\nbrake_release_test = false\n{keys}localization_motion = \"none\"\n"
            ))
        };
        assert!(matches!(
            with("main_contactor = \"open_request\"\n"),
            Err(ConfigError::SelfTest(_))
        ));
        for reclose in ["plc_auto", "manual_reset"] {
            let config = with(&format!(
                "main_contactor = \"open_request\"\nmain_contactor_reclose = \"{reclose}\"\n"
            ))
            .unwrap();
            assert_eq!(
                config.self_test.main_contactor,
                MainContactorTest::OpenRequest
            );
        }
    }

    /// The brake release test needs its level limit, within reason, and the brake's
    /// release switches checked; a limit without the test is refused. A model that
    /// refuses work until tested refuses it while the test is unconfirmed, unless it
    /// says otherwise for that code.
    #[test]
    fn the_brake_release_test_needs_its_level_limit_and_the_brakes_switches() {
        let with = |keys: &str| {
            ModelConfig::from_toml_str(&format!(
                "[robot]\nname = \"r\"\n[self_test]\n{keys}main_contactor = \"none\"\nlocalization_motion = \"none\"\n"
            ))
        };
        let testing = "brake = \"feedback\"\nbrake_release_test = true\n";
        let config = with(&format!("{testing}level_limit_deg = 2.0\n")).unwrap();
        let limit = config.self_test.release_test_limit_rad().unwrap();
        assert!((limit - 2.0_f64.to_radians()).abs() < 1e-12);
        for keys in [
            testing.to_owned(),
            format!("{testing}level_limit_deg = 0.0\n"),
            format!("{testing}level_limit_deg = 10.5\n"),
            format!("{testing}level_limit_deg = nan\n"),
            "brake = \"none\"\nbrake_release_test = true\nlevel_limit_deg = 2.0\n".to_owned(),
            "brake = \"feedback\"\nbrake_release_test = false\nlevel_limit_deg = 2.0\n".to_owned(),
        ] {
            assert!(
                matches!(with(&keys), Err(ConfigError::SelfTest(_))),
                "{keys}"
            );
        }
        let off = with("brake = \"none\"\nbrake_release_test = false\n").unwrap();
        assert_eq!(off.self_test.release_test_limit_rad(), None);

        let unconfirmed = probe_robot::alarm::codes::BRAKE_REENGAGE_UNCONFIRMED;
        assert!(
            !off.alarm_table().unwrap().blocks_work(unconfirmed),
            "a warning"
        );
        let blocking = format!("{testing}level_limit_deg = 2.0\nblock_work_until_tested = true\n");
        assert!(
            with(&blocking)
                .unwrap()
                .alarm_table()
                .unwrap()
                .blocks_work(unconfirmed)
        );
        let overridden = ModelConfig::from_toml_str(&format!(
            "[robot]\nname = \"r\"\n[self_test]\n{blocking}main_contactor = \"none\"\nlocalization_motion = \"none\"\n[alarms.BRAKE_REENGAGE_UNCONFIRMED]\nblocks_work = false\n"
        ))
        .unwrap();
        assert!(
            !overridden.alarm_table().unwrap().blocks_work(unconfirmed),
            "its own say wins"
        );
    }

    #[test]
    fn parses_minimal_config_with_defaults() {
        let cfg = parse(
            r#"
            [robot]
            name = "minimal"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.robot.name, "minimal");
        assert_eq!(cfg.robot.control_interval_ms, 20);
        // Algorithms default to the stub strategy.
        assert_eq!(cfg.algorithms.localization.kind, "stub");
        assert_eq!(cfg.algorithms.navigation.kind, "stub");
        assert!(cfg.devices.is_empty());
        assert!(cfg.attachment.is_none());
    }

    #[test]
    fn parses_full_virtual_config() {
        let cfg = parse(
            r#"
            [robot]
            name = "virtual-default"
            control_interval_ms = 25

            [algorithms.localization]
            type = "reflector"

            [algorithms.navigation]
            type = "mppi"
            source = "builtin"

            [[devices]]
            id = "battery_main"
            type = "virtual_battery"
            initial_soc = 0.8
            drain_per_cycle = 0.001

            [attachment]
            id = "fork-1"
            type = "virtual_lift"
            control = "direct"
            rate_m_s = 0.05
            up_limit_m = 1.2
            "#,
        )
        .unwrap();

        assert_eq!(cfg.robot.control_interval_ms, 25);
        assert_eq!(cfg.algorithms.localization.kind, "reflector");
        assert_eq!(cfg.algorithms.navigation.source.as_deref(), Some("builtin"));

        assert_eq!(cfg.devices.len(), 1);
        let dev = &cfg.devices[0];
        assert_eq!(dev.kind, "virtual_battery");
        assert!((dev.params["initial_soc"].as_float().unwrap() - 0.8).abs() < 1e-9);

        let att = cfg.attachment.unwrap();
        assert_eq!(att.kind, "virtual_lift");
        assert_eq!(att.control, "direct");
        assert!((att.params["up_limit_m"].as_float().unwrap() - 1.2).abs() < 1e-9);
    }

    #[test]
    fn alarm_overrides_reach_the_table_and_an_unknown_code_stops_the_load() {
        use probe_robot::alarm::codes;

        let cfg = parse(
            r#"
            [robot]
            name = "overrides"

            [alarms.BATTERY_SOC_WARNING]
            grade = "Danger"

            [alarms.BMS_CALIBRATION_INVALID]
            debounce_ms = 200
            "#,
        )
        .unwrap();
        let table = cfg.alarm_table().unwrap();
        assert_eq!(table.grade(codes::BATTERY_SOC_WARNING), AlarmGrade::Danger);
        assert_eq!(table.debounce_ms(codes::BMS_CALIBRATION_INVALID), 200);
        assert_eq!(
            table.grade(codes::BMS_CALIBRATION_INVALID),
            AlarmGrade::Warning
        );

        let err = parse(
            "[robot]
name = \"typo\"
[alarms.BATTERY_SOC_WARNNG]
grade = \"Danger\"",
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::UnknownAlarm(ref c) if c == "BATTERY_SOC_WARNNG"));
    }

    #[test]
    fn stop_attributes_reach_the_table_for_pausing_codes_only() {
        use probe_robot::alarm::codes;
        use probe_robot::alarm::{ActiveAlarms, Pause};

        let cfg = parse(
            r#"
            [robot]
            name = "scanner"

            [alarms.BMS_COMMUNICATION_LOST]
            stop = "immediate"
            resume_hold_ms = 5000

            [alarms.BMS_CELL_OV_WARNING]
            grade = "Warning"
            slow_factor = 0.3
            "#,
        )
        .unwrap();
        let table = cfg.alarm_table().unwrap();
        let mut active = ActiveAlarms::NONE;
        active.raise(codes::BMS_COMMUNICATION_LOST);
        assert_eq!(
            table.pause(&active),
            Some(Pause {
                mode: StopMode::Immediate,
                resume_hold_ms: 5000
            })
        );
        active.raise(codes::BMS_CELL_OV_WARNING);
        assert_eq!(table.slow_factor(&active), Some(0.3));

        for (body, expect_stop) in [
            (
                "[alarms.INTERLOCK_ESTOP_INPUT]\nresume_hold_ms = 3000",
                true,
            ),
            ("[alarms.STOP_LATCHED]\nstop = \"decelerate\"", true),
            ("[alarms.BMS_CELL_OV_WARNING]\nslow_factor = 0.0", false),
            ("[alarms.BMS_CELL_OV_WARNING]\nslow_factor = 1.5", false),
        ] {
            let err = parse(&format!("[robot]\nname = \"bad\"\n{body}")).unwrap_err();
            if expect_stop {
                assert!(
                    matches!(err, ConfigError::StopAttribute(_)),
                    "{body}: {err}"
                );
            } else {
                assert!(matches!(err, ConfigError::SlowFactor(_)), "{body}: {err}");
            }
        }
    }

    #[test]
    fn whether_a_code_refuses_new_work_is_the_models_to_say_below_a_stop() {
        use probe_robot::alarm::codes;

        let cfg = parse(
            r#"
            [robot]
            name = "admission"

            [alarms.BATTERY_SOC_WARNING]
            blocks_work = true

            [alarms.SAFETY_FIELD_SW_PROTECTIVE]
            blocks_work = false
            "#,
        )
        .unwrap();
        let table = cfg.alarm_table().unwrap();
        assert!(table.blocks_work(codes::BATTERY_SOC_WARNING));
        assert!(!table.blocks_work(codes::SAFETY_FIELD_SW_PROTECTIVE));

        let err = parse(
            "[robot]
name = \"bad\"
[alarms.INTERLOCK_ESTOP_INPUT]
blocks_work = false",
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::StopAdmitsWork(ref c) if c == "INTERLOCK_ESTOP_INPUT"));
    }

    #[test]
    fn a_debounce_on_a_stopping_code_stops_the_load() {
        let err = parse(
            "[robot]
name = \"late\"
[alarms.INTERLOCK_ESTOP_INPUT]
debounce_ms = 1000",
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::StopDebounced(ref c) if c == "INTERLOCK_ESTOP_INPUT"));

        // Lowering the grade first does not open the door: that is refused on its own.
        let err = parse(
            "[robot]
name = \"late\"
[alarms.INTERLOCK_ESTOP_INPUT]
grade = \"Warning\"
debounce_ms = 1000",
        )
        .unwrap_err();
        assert!(matches!(err, ConfigError::StopLowered(_)));

        // The BMS's sensor fault is such a stop: a model can neither hold it back nor
        // lower it.
        for attribute in ["debounce_ms = 200", "grade = \"Warning\""] {
            let err = parse(&format!(
                "[robot]\nname = \"bms\"\n[alarms.BMS_SENSOR_FAULT]\n{attribute}"
            ))
            .unwrap_err();
            assert!(
                matches!(
                    err,
                    ConfigError::StopDebounced(ref c) | ConfigError::StopLowered(ref c)
                        if c == "BMS_SENSOR_FAULT"
                ),
                "{attribute}: {err:?}"
            );
        }

        // Raising is the model's call.
        parse(
            "[robot]
name = \"strict\"
[alarms.ESTOP_REQUESTED]
grade = \"Critical\"",
        )
        .expect("a stop may be raised");

        parse(
            "[robot]
name = \"zero\"
[alarms.INTERLOCK_ESTOP_INPUT]
debounce_ms = 0",
        )
        .expect("zero is no debounce");
    }

    #[test]
    fn rejects_malformed_toml() {
        let err = parse("this is not = valid [toml").unwrap_err();
        assert!(matches!(err, ConfigError::Parse(_)));
    }

    #[test]
    fn missing_required_robot_section_errors() {
        let err = parse("[algorithms.localization]\ntype = \"stub\"").unwrap_err();
        assert!(matches!(err, ConfigError::Parse(_)));
    }

    #[test]
    fn the_docking_tolerance_is_the_models_own_or_none_and_must_be_positive() {
        let model = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
            .unwrap()
            .dock_tolerance()
        };
        assert_eq!(model("").unwrap(), None);
        assert_eq!(
            model(
                "[docking]
tolerance_m = 0.01
tolerance_rad = 0.02
"
            )
            .unwrap(),
            Some(probe_fleet_interface::equipment::DockTolerance {
                position_m: 0.01,
                heading_rad: 0.02,
            })
        );
        assert!(matches!(
            model("[docking]\ntolerance_m = 0\ntolerance_rad = 0.02\n"),
            Err(ConfigError::Docking("tolerance_m"))
        ));
        assert!(matches!(
            model("[docking]\ntolerance_m = 0.01\ntolerance_rad = -1\n"),
            Err(ConfigError::Docking("tolerance_rad"))
        ));
    }

    #[test]
    fn a_fork_is_the_models_own_or_none_and_kept_in_range() {
        let model = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
            .unwrap()
            .fork()
        };
        assert_eq!(model("").unwrap(), None);
        let fork = "[fork]\nlowered_mm = 80\nraised_mm = 1580\nunder_mm = 30\nover_mm = 50\ntolerance_mm = 4\nwait_s = 30\n";
        assert_eq!(
            model(fork).unwrap(),
            Some(ForkSection {
                lowered_mm: 80,
                raised_mm: 1580,
                under_mm: 30,
                over_mm: 50,
                tolerance_mm: 4,
                leave_within_mm: None,
                wait_s: 30.0,
            })
        );
        assert_eq!(
            model(&format!("{fork}leave_within_mm = 0\n"))
                .unwrap()
                .unwrap()
                .leave_within_mm,
            Some(0)
        );
        for bad in [
            fork.replace("lowered_mm = 80", "lowered_mm = -1"),
            fork.replace("raised_mm = 1580", "raised_mm = 80"),
            fork.replace("under_mm = 30", "under_mm = -1"),
            fork.replace("over_mm = 50", "over_mm = -1"),
            fork.replace("tolerance_mm = 4", "tolerance_mm = 0"),
            fork.replace("wait_s = 30", "wait_s = 0"),
            fork.replace("wait_s = 30", "wait_s = 4000"),
            format!("{fork}leave_within_mm = -1\n"),
        ] {
            assert!(
                matches!(model(&bad), Err(ConfigError::Fork(_))),
                "refused: {bad}"
            );
        }
    }

    /// A single-steer wheel's limit comes from the model, 45° when left out; one
    /// that steers under 90° rounds its corners off and so must drive curves.
    #[test]
    fn the_steering_limit_comes_from_the_model_and_rounding_needs_curves() {
        let model = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
            .unwrap()
        };
        let curves = "[curve_drive]
lateral_accel_mps2 = 0.5
";
        assert!(
            (model("").max_steer_angle().unwrap() - probe_robot::motor::DEFAULT_MAX_STEER_RAD)
                .abs()
                < 1e-12,
            "a differential drive has nothing to round"
        );
        let steer = |deg: &str, extra: &str| {
            model(&format!(
                "[drive]
kinematics = \"SingleSteer\"
wheelbase_m = 1.2
{deg}
{extra}"
            ))
            .max_steer_angle()
        };
        assert!((steer("max_steer_deg = 90", "").unwrap() - FRAC_PI_2).abs() < 1e-12);
        assert!((steer("max_steer_deg = 60", curves).unwrap() - 60_f64.to_radians()).abs() < 1e-12);
        assert!(matches!(steer("", ""), Err(ConfigError::CornersNeedCurves)));
        assert!(matches!(
            steer("max_steer_deg = 60", ""),
            Err(ConfigError::CornersNeedCurves)
        ));
        assert!(matches!(
            steer("max_steer_deg = 0", curves),
            Err(ConfigError::SteerAngle)
        ));
        assert!(matches!(
            steer("max_steer_deg = 200", curves),
            Err(ConfigError::SteerAngle)
        ));
    }

    #[test]
    fn the_drive_and_transfer_sides_come_from_the_model() {
        let model = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
            .unwrap()
        };
        let plain = model("");
        assert_eq!(
            plain.kinematics().unwrap(),
            (KinematicsModel::Differential, 0.5)
        );
        assert_eq!(plain.transfer_sides().unwrap(), []);

        let omni = model(
            "[drive]
kinematics = \"Mecanum\"
wheelbase_m = 0.6

[[transfer_sides]]
angle_rad = 1.5

[[transfer_sides]]
angle_rad = -1.5
",
        );
        assert_eq!(omni.kinematics().unwrap(), (KinematicsModel::Mecanum, 0.6));
        assert!(!plain.brakes_without_regen() && !omni.brakes_without_regen());
        assert!(
            model("[drive]\nkinematics = \"Differential\"\nbrakes_without_regen = true\n")
                .brakes_without_regen()
        );
        assert_eq!(
            omni.transfer_sides().unwrap(),
            [
                TransferSide { angle_rad: 1.5 },
                TransferSide { angle_rad: -1.5 },
            ]
        );

        assert!(matches!(
            model("[drive]\nkinematics = \"Differential\"\nwheelbase_m = 0\n").kinematics(),
            Err(ConfigError::Wheelbase)
        ));
        assert!(matches!(
            model("[[transfer_sides]]\nangle_rad = nan\n").transfer_sides(),
            Err(ConfigError::TransferSide(0))
        ));
        assert_eq!(plain.charge_sides().unwrap(), []);
        assert_eq!(
            model("[[charge_sides]]\nangle_rad = 3.0\n")
                .charge_sides()
                .unwrap(),
            [TransferSide { angle_rad: 3.0 }]
        );
        assert!(matches!(
            model("[[charge_sides]]\nangle_rad = nan\n").charge_sides(),
            Err(ConfigError::ChargeSide(0))
        ));
    }

    #[test]
    fn precise_drive_takes_the_models_values_and_defaults_for_the_rest() {
        let model = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
            .unwrap()
            .leg_tuning()
        };
        assert_eq!(model("").unwrap(), LegTuning::default());
        assert_eq!(
            model("[precise_drive]\ncreep_mps = 0.03\nstop_m = 0.003\n").unwrap(),
            LegTuning {
                creep_mps: 0.03,
                stop_m: 0.003,
                ..LegTuning::default()
            }
        );
        assert!(matches!(
            model("[precise_drive]\nstop_m = 0\n"),
            Err(ConfigError::PreciseDrive(_))
        ));
        assert!(matches!(
            model("[precise_drive]\nalign_rad = 0.2\ndepart_rad = 0.1\n"),
            Err(ConfigError::PreciseDrive(
                "align_rad must not exceed depart_rad"
            ))
        ));
        assert!(matches!(
            model("[precise_drive]\nsettle_mps = 0.1\n"),
            Err(ConfigError::PreciseDrive(
                "settle_mps must not exceed creep_mps"
            ))
        ));
        assert!(matches!(
            model("[precise_drive]\nnode_stop_m = 0.06\n"),
            Err(ConfigError::PreciseDrive(
                "node_stop_m must not exceed the precise position on a node, 0.05 m"
            ))
        ));
        assert!(
            model("[precise_drive]\nnode_stop_m = 0.05\n").is_ok(),
            "the precise position itself is allowed"
        );
        assert!(
            parse("[robot]\nname = \"r\"\n[precise_drive]\nspeed = 1\n").is_err(),
            "an unknown key is refused"
        );

        assert_eq!(
            model("[curve_drive]\nlateral_accel_mps2 = 0.4\n")
                .unwrap()
                .curve_lateral_accel,
            Some(0.4),
            "curves without [precise_drive]"
        );
        assert_eq!(
            model("[precise_drive]\nstop_m = 0.003\n[curve_drive]\nlateral_accel_mps2 = 0.4\n")
                .unwrap()
                .curve_lateral_accel,
            Some(0.4),
            "and with it"
        );
        for bad in ["0", "-0.1", "nan", "inf"] {
            assert!(
                matches!(
                    model(&format!("[curve_drive]\nlateral_accel_mps2 = {bad}\n")),
                    Err(ConfigError::CurveDrive("lateral_accel_mps2"))
                ),
                "{bad}"
            );
        }
        let joined = model("[curve_drive]\nlateral_accel_mps2 = 0.4\njoin_offset_m = 0.02\n");
        assert!((joined.unwrap().join_offset_m - 0.02).abs() < 1e-12);
        let unwritten = model("[curve_drive]\nlateral_accel_mps2 = 0.4\n").unwrap();
        assert!((unwritten.join_offset_m - LegTuning::default().join_offset_m).abs() < 1e-12);
        assert!(matches!(
            model("[curve_drive]\nlateral_accel_mps2 = 0.4\njoin_offset_m = 0\n"),
            Err(ConfigError::CurveDrive("join_offset_m"))
        ));
        assert!(
            parse("[robot]\nname = \"r\"\n[curve_drive]\n").is_err(),
            "the limit is written, not assumed"
        );
    }

    #[test]
    fn the_battery_temperatures_are_the_models_and_a_bad_set_stops_the_load() {
        let model = |section: &str| parse(&format!("[robot]\nname = \"r\"\n{section}"));
        let limits = |section: &str| model(section).unwrap().battery_temperature().unwrap();
        assert_eq!(limits(""), BatteryTemperatureLimits::DEFAULT);
        assert_eq!(
            limits("[battery_temperature]\nlow_c = -20\n"),
            BatteryTemperatureLimits::new(50.0, 55.0, 60.0, -20.0).unwrap(),
            "one named, the rest left at their defaults"
        );
        assert_eq!(
            limits(
                "[battery_temperature]\nwarning_c = 55\ndanger_c = 60\nemergency_c = 65.5\n\
                 low_c = -20\n"
            ),
            BatteryTemperatureLimits::new(55.0, 60.0, 65.5, -20.0).unwrap()
        );
        for bad in ["warning_c = 55", "emergency_c = 140", "low_c = nan"] {
            assert!(
                matches!(
                    model(&format!("[battery_temperature]\n{bad}\n")),
                    Err(ConfigError::BatteryTemperature(_))
                ),
                "{bad}"
            );
        }
        assert!(
            model("[battery_temperature]\nwarn_c = 50\n").is_err(),
            "a misspelt key is refused"
        );
    }

    #[test]
    fn the_first_pose_timeout_is_the_models_or_the_algorithms_own() {
        let model = |line: &str| {
            parse(&format!(
                "[robot]\nname = \"r\"\n[algorithms.localization]\ntype = \"stub\"\n{line}\n"
            ))
        };
        let timeout = |line: &str| model(line).unwrap().first_pose_timeout().unwrap();
        assert_eq!(timeout(""), None);
        assert_eq!(
            timeout("initial_pose_timeout_s = 90"),
            Some(std::time::Duration::from_secs(90))
        );
        assert_eq!(
            timeout("initial_pose_timeout_s = 1000000"),
            Some(std::time::Duration::from_secs(1_000_000)),
            "a file is not held to the limits of a fleet"
        );
        for bad in ["-1", "nan", "1e30"] {
            assert!(
                matches!(
                    model(&format!("initial_pose_timeout_s = {bad}")),
                    Err(ConfigError::FirstPoseTimeout)
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_start_warning_takes_its_times_from_the_model_and_defaults_for_the_rest() {
        let model = |section: &str| {
            parse(&format!(
                "[robot]
name = \"r\"
{section}"
            ))
            .unwrap()
            .start_warning()
        };
        assert_eq!(model("").unwrap(), StartWarningConfig::default());
        assert_eq!(
            model(
                "[start_warning]
standstill_s = 30
warning_s = 3.5
"
            )
            .unwrap(),
            StartWarningConfig {
                standstill_ms: 30_000,
                warning_ms: 3_500,
            }
        );
        assert_eq!(
            model(
                "[start_warning]
warning_s = 0
"
            )
            .unwrap(),
            StartWarningConfig {
                warning_ms: 0,
                ..StartWarningConfig::default()
            },
            "no warning, the standstill left at its default"
        );
        for bad in ["standstill_s = -1", "warning_s = 4000", "warning_s = nan"] {
            assert!(
                matches!(
                    model(&format!(
                        "[start_warning]
{bad}
"
                    )),
                    Err(ConfigError::StartWarning(_))
                ),
                "{bad}"
            );
        }
        assert!(
            parse(
                "[robot]
name = \"r\"
[start_warning]
warn_s = 1
"
            )
            .is_err(),
            "a misspelt key is refused"
        );
    }

    #[test]
    fn safety_fields_resolve_and_bad_ones_stop_the_start() {
        use probe_robot::Situation;

        let base = r#"
            [robot]
            name = "fields"

            [safety_fields]
            speed_guard = "safety_controller"
            fast_above_mps = 0.8

            [safety_fields.sizing]
            reaction_s = 0.3
            brake_decel_mps2 = 1.0
            supplement_m = 0.15
            obstacle_speed_mps = 0.0
            warning_reaction_s = 0.15
            normal_decel_mps2 = 0.5
            creep_speed_mps = 0.3
            min_band_m = 0.3
            max_reach_m = 10.0
            max_warnings = 10

            [[safety_fields.sets]]
            id = 0
            max_speed_mps = 0.3
            protective_m = 0.3
            situations = ["standing", "reverse", "rotate"]

            [[safety_fields.sets]]
            id = 1
            max_speed_mps = 0.8
            protective_m = 0.75
            situations = ["forward"]
        "#;
        let extra = |situation: &str, protective_m: f64| {
            format!(
                "{base}\n[[safety_fields.sets]]\nid = 2\nmax_speed_mps = 1.5\n\
                 protective_m = {protective_m}\nsituations = [\"{situation}\"]\n"
            )
        };
        let cfg = parse(&extra("forward_fast", 1.8)).unwrap();
        let sets = cfg.field_sets().unwrap().unwrap();
        assert_eq!(sets.set_for(Situation::ForwardFast).unwrap().id, 2);
        assert_eq!(sets.set_for(Situation::CurveLeft).unwrap().id, 1);
        assert_eq!(
            sets.plan(2).unwrap().warnings(),
            9,
            "1.5 m/s splits into nine"
        );
        assert_eq!(sets.speed_guard(), SpeedGuard::SafetyController);
        assert!(
            parse("[robot]\nname = \"none\"")
                .unwrap()
                .field_sets()
                .unwrap()
                .is_none()
        );

        let err = parse(&extra("forwrd_fast", 1.8)).unwrap_err();
        assert!(matches!(err, ConfigError::UnknownSituation(_)), "{err}");
        let err = parse(&extra("forward", 1.8)).unwrap_err();
        assert!(matches!(err, ConfigError::FieldSets(_)), "{err}");

        // 1.5 m/s needs 1.725 m: a 1.2 m protective field cannot stop it in time.
        let err = parse(&extra("forward_fast", 1.2)).unwrap_err();
        assert!(
            matches!(
                err,
                ConfigError::FieldSets(probe_robot::FieldSetError::TooFast { id: 2, .. })
            ),
            "{err}"
        );
        // A protective field the model cannot measure is refused before any comparison.
        for invalid in ["nan", "inf", "-inf", "-0.1", "0.0"] {
            let model = base.replace("protective_m = 0.75", &format!("protective_m = {invalid}"));
            let err = parse(&model).unwrap_err();
            assert!(
                matches!(
                    err,
                    ConfigError::FieldSets(probe_robot::FieldSetError::Protective(1))
                ),
                "rejects {invalid}: {err}"
            );
        }
        let no_guard = base.replace("speed_guard = \"safety_controller\"", "");
        assert!(parse(&no_guard).is_err(), "speed_guard is required");
        let no_sizing = base.replace("[safety_fields.sizing]", "[unused]");
        assert!(parse(&no_sizing).is_err(), "sizing is required");
    }
}
