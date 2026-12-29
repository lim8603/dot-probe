//! Algo / Device / Attachment factories — the concrete assembly registry.
//!
//! This is the layer ADR-016 says may depend on `plugins/`: it maps the
//! plugin-selector strings in a [`ModelConfig`]
//! onto concrete plugin constructors. The schema lives in `core/probe-runtime`
//! (plugin-agnostic); the string → constructor knowledge lives here.
//!
//! Selectors are feature-gated (ADR-006 §3.3): a build without the `reflector`
//! / `virtual` feature reports [`FactoryError::FeatureDisabled`] rather than
//! silently substituting, so a misconfigured deployment fails fast.

use std::fmt;

use probe_device::PioCapability;
use probe_fleet_interface::equipment::{DoorPass, EquipmentStep};
use probe_localization::{LocalizationPort, StubLocalization};
use probe_navigation::{NavigationPort, StubNavigation};
use probe_perception::{PerceptionPort, StubPerception};
use probe_robot::Pose;
use probe_runtime::attachment_runtime::AttachmentRuntime;
use probe_runtime::config::{
    AlgoChoice, AttachmentSection, DeviceSection, ModelConfig, SimulationLevel, SimulationSection,
};
use probe_runtime::device_task::{DeviceTaskConfig, ReconnectConfig};
use probe_runtime::pio_binding::PioHandle;
use probe_runtime::{DeviceBoot, PowerRail, RobotProcess};
use probe_runtime::{IdentifierReader, PayloadReading};

use crate::port_work::TransferSensing;
use crate::sim_localization::{PlaceLost, SimLocalization};

/// Error assembling a plugin from config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactoryError {
    /// The selector string is not known for this slot.
    UnknownKind { slot: &'static str, kind: String },
    /// The selector is known but its feature was not compiled in.
    // RATIONALE (dead_code): only constructed in builds that disable a feature
    // (e.g. `--no-default-features`); under the default feature set every
    // selector's feature is present, so this arm is never taken there.
    #[allow(dead_code)]
    FeatureDisabled {
        slot: &'static str,
        kind: String,
        feature: &'static str,
    },
    /// The model asks for something that is not implemented yet.
    NotImplemented(&'static str),
    /// A device param has the wrong type or value.
    #[cfg_attr(
        not(feature = "virtual"),
        allow(dead_code, reason = "only the virtual devices read params")
    )]
    InvalidParam {
        device: String,
        key: &'static str,
        expected: &'static str,
    },
    /// The robot process refused the device.
    #[cfg_attr(
        not(feature = "virtual"),
        allow(dead_code, reason = "every device kind needs the virtual feature")
    )]
    Attach { device: String, reason: String },
    /// The model declares something its devices cannot serve.
    Incomplete(&'static str),
}

impl fmt::Display for FactoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKind { slot, kind } => {
                write!(f, "unknown {slot} type '{kind}'")
            }
            Self::FeatureDisabled {
                slot,
                kind,
                feature,
            } => write!(
                f,
                "{slot} type '{kind}' requires the '{feature}' feature (not compiled in)"
            ),
            Self::NotImplemented(what) => write!(f, "not implemented yet: {what}"),
            Self::InvalidParam {
                device,
                key,
                expected,
            } => write!(f, "device '{device}': {key} must be {expected}"),
            Self::Attach { device, reason } => write!(f, "device '{device}': {reason}"),
            Self::Incomplete(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for FactoryError {}

/// Reads a float param, falling back to `default`.
#[cfg(feature = "virtual")]
fn float_param(
    params: &std::collections::BTreeMap<String, toml::Value>,
    key: &str,
    default: f64,
) -> f64 {
    params
        .get(key)
        .and_then(toml::Value::as_float)
        .unwrap_or(default)
}

/// The two ends a virtual transfer device moves its payload between.
pub struct TransferPeer {
    /// The port the robot faces, if any.
    pub port: Box<dyn Fn() -> Option<PortSide> + Send + Sync>,
    /// Whether the robot carries a payload, as the device's load sensor reads.
    pub carried: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl std::fmt::Debug for TransferPeer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("TransferPeer");
        shown
            .field("carried", &self.carried)
            .finish_non_exhaustive()
    }
}

/// The port a simulated robot faces, as its virtual transfer device sees it.
#[derive(Debug, Clone)]
pub struct PortSide {
    /// The port's material flag.
    pub material: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Its load surface above the floor at its contact node, in mm, when the step
    /// gave it.
    pub surface_mm: Option<i32>,
}

/// What a simulated robot sets up from a task's step before its handshake: the
/// equipment at the step's port.
pub type PortSetUp = Box<dyn Fn(&EquipmentStep) -> Result<(), String> + Send + Sync>;

/// What a simulated robot sets up before it runs a door's protocol in front of
/// the door: the door its task's route passes.
pub type DoorSetUp = Box<dyn Fn(&DoorPass) -> Result<(), String> + Send + Sync>;

// ── AlgoFactory ──────────────────────────────────────────────────────────

/// The localization a model runs: the simulated one for a robot simulated down to its
/// localization, from its start pose, with the way to have it lose its place, else the
/// configured algorithm (ADR-011).
///
/// # Errors
/// [`FactoryError::NotImplemented`] for sensor-level simulation, which has no simulated
/// scanner yet; otherwise as [`build_localization`].
pub fn localization_for(
    choice: &AlgoChoice,
    simulation: Option<SimulationSection>,
) -> Result<(Box<dyn LocalizationPort>, Option<PlaceLost>), FactoryError> {
    match simulation.map(|s| (s.level, s.start)) {
        Some((SimulationLevel::Localization, start)) => {
            let at = start.map_or(Pose::ORIGIN, |p| Pose::new(p.x, p.y, p.theta));
            let lost = PlaceLost::default();
            Ok((Box::new(SimLocalization::new(at, lost.clone())), Some(lost)))
        }
        Some((SimulationLevel::Sensor, _)) => Err(FactoryError::NotImplemented(
            "sensor-level simulation: no simulated scanner feeds the localization yet; \
             use [simulation] level = \"localization\"",
        )),
        None => Ok((build_localization(choice)?, None)),
    }
}

/// Builds the localization strategy named by `choice`.
///
/// # Errors
/// [`FactoryError`] if the selector is unknown or its feature is disabled.
pub fn build_localization(choice: &AlgoChoice) -> Result<Box<dyn LocalizationPort>, FactoryError> {
    match choice.kind.as_str() {
        "stub" => Ok(Box::new(StubLocalization::new(Pose::ORIGIN))),
        #[cfg(feature = "reflector")]
        "reflector" => {
            use probe_localization_reflector::{
                Landmark, ReflectorConfig, ReflectorLocalization, ReflectorMap, ReflectorType,
            };
            // A small default landmark map — a deployment overrides this from
            // its map pack (follow-up); here it proves the strategy assembles.
            let map = ReflectorMap::new(vec![
                Landmark {
                    id: 1,
                    x: 0.0,
                    y: 0.0,
                    reflector_type: ReflectorType::Cylindrical,
                },
                Landmark {
                    id: 2,
                    x: 5.0,
                    y: 0.0,
                    reflector_type: ReflectorType::Cylindrical,
                },
                Landmark {
                    id: 3,
                    x: 0.0,
                    y: 5.0,
                    reflector_type: ReflectorType::Cylindrical,
                },
            ]);
            Ok(Box::new(ReflectorLocalization::new(
                ReflectorConfig::default(),
                map,
            )))
        }
        #[cfg(not(feature = "reflector"))]
        "reflector" => Err(FactoryError::FeatureDisabled {
            slot: "localization",
            kind: "reflector".to_string(),
            feature: "reflector",
        }),
        other => Err(FactoryError::UnknownKind {
            slot: "localization",
            kind: other.to_string(),
        }),
    }
}

/// Builds the navigation strategy named by `choice`.
///
/// Only `"stub"` is wired today; the hierarchical-MPPI navigator has a
/// composite constructor (dynamics + cost set + grid) whose config-driven
/// assembly is a follow-up.
///
/// # Errors
/// [`FactoryError::UnknownKind`] for any non-`"stub"` selector.
pub fn build_navigation(choice: &AlgoChoice) -> Result<Box<dyn NavigationPort>, FactoryError> {
    match choice.kind.as_str() {
        "stub" => Ok(Box::new(StubNavigation::new())),
        other => Err(FactoryError::UnknownKind {
            slot: "navigation",
            kind: other.to_string(),
        }),
    }
}

/// Builds the perception strategy named by `choice`.
///
/// Only `"stub"` is wired today (the traversal-grid crate is a data structure,
/// not yet a `PerceptionPort` plugin).
///
/// # Errors
/// [`FactoryError::UnknownKind`] for any non-`"stub"` selector.
pub fn build_perception(choice: &AlgoChoice) -> Result<Box<dyn PerceptionPort>, FactoryError> {
    match choice.kind.as_str() {
        "stub" => Ok(Box::new(StubPerception::new())),
        other => Err(FactoryError::UnknownKind {
            slot: "perception",
            kind: other.to_string(),
        }),
    }
}

// ── DeviceFactory ────────────────────────────────────────────────────────

/// What a device section became once it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "virtual"),
    allow(dead_code, reason = "every device kind needs the virtual feature")
)]
pub enum DeviceRole {
    /// The BMS: the safety thread grades the battery from its frames.
    Bms,
    /// The contactor bank: the safety thread grades welds, faults and a charge
    /// contactor left closed.
    Contactor,
    /// The protective-stop device: the safety thread reads its E-Stop and fields, and
    /// the control loop selects its field set.
    ProtectiveStop,
    /// The operating switch: its position sets the robot's mode.
    OperatingSwitch,
    /// The brake: held while the robot stands or safety demands it, released to drive.
    Brake,
    /// The indicators: they show the robot's state and give the start warning.
    Indicator,
    /// The PIO module: the robot's handshake with equipment runs through it.
    Pio,
    /// A payload sensor that looks from the entry node, before the robot goes in.
    PayloadScan,
    /// A payload sensor at the fork, read once it is in and before it lifts.
    ForkSeat,
    /// The reader of payload identifiers.
    IdentifierReader,
    /// The system panel: its reset button resets alarms, or the whole robot when held.
    SystemPanel,
    /// The IMU: the localization reads it.
    Imu,
}

impl fmt::Display for DeviceRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bms => "BMS",
            Self::Contactor => "contactor",
            Self::ProtectiveStop => "protective stop",
            Self::OperatingSwitch => "operating switch",
            Self::Brake => "brake",
            Self::Indicator => "indicator",
            Self::Pio => "PIO module",
            Self::PayloadScan => "payload scan",
            Self::ForkSeat => "fork seat",
            Self::IdentifierReader => "identifier reader",
            Self::SystemPanel => "system panel",
            Self::Imu => "IMU",
        })
    }
}

/// Whether `config` has a BMS among its devices. The process must be told before it
/// spawns ([`RobotProcessConfig::with_battery_from_device`]): the battery then comes
/// from the device and the runtime stops simulating it.
///
/// [`RobotProcessConfig::with_battery_from_device`]: probe_runtime::RobotProcessConfig::with_battery_from_device
#[must_use]
pub fn takes_battery_from_device(config: &ModelConfig) -> bool {
    config.devices.iter().any(|d| d.kind == "virtual_battery")
}

/// The pack's capacity, Ah, as the model's BMS device gives it in `capacity_ah`;
/// `None` when it does not. The charge-progress monitor sets the current that
/// flowed against the `SoC` rise by it, so the process must be told before it
/// spawns.
///
/// # Errors
/// [`FactoryError::InvalidParam`] for a capacity that is not a positive number.
pub fn battery_capacity_ah(config: &ModelConfig) -> Result<Option<f32>, FactoryError> {
    config
        .devices
        .iter()
        .find(|d| d.kind == "virtual_battery")
        .map_or(Ok(None), battery_capacity_ah_of)
}

/// `capacity_ah` of the BMS device `section`, Ah; `None` when it gives none.
fn battery_capacity_ah_of(section: &DeviceSection) -> Result<Option<f32>, FactoryError> {
    let capacity = number_param(
        section,
        "capacity_ah",
        |n| n.is_finite() && n > 0.0,
        "a positive number of amp-hours",
    )?;
    // A pack's capacity is far inside f32.
    #[allow(clippy::cast_possible_truncation)]
    Ok(capacity.map(|n| n as f32))
}

/// The number param `key` of `section`, whole or not, when `accept` takes it;
/// `None` when absent.
fn number_param(
    section: &DeviceSection,
    key: &'static str,
    accept: impl Fn(f64) -> bool,
    expected: &'static str,
) -> Result<Option<f64>, FactoryError> {
    let Some(value) = section.params.get(key) else {
        return Ok(None);
    };
    // A whole number in a model is small, which f64 holds exactly.
    #[allow(clippy::cast_precision_loss)]
    let number = value
        .as_float()
        .or_else(|| value.as_integer().map(|n| n as f64));
    number
        .filter(|n| accept(*n))
        .map(Some)
        .ok_or_else(|| FactoryError::InvalidParam {
            device: section.id.clone(),
            key,
            expected,
        })
}

/// The causes a simulation puts on the robot's virtual devices.
#[cfg(feature = "virtual")]
pub type Causes = crate::causes::Causes;
/// Nothing to put causes on without virtual devices.
#[cfg(not(feature = "virtual"))]
#[derive(Debug, Clone, Default)]
pub struct Causes {
    _nothing: (),
}

#[cfg(not(feature = "virtual"))]
impl Causes {
    /// Drops the way to lose the place: no cause can name it here.
    pub(crate) fn with_place_lost(self, _lost: Option<PlaceLost>) -> Self {
        self
    }
}

/// When the motion the transfer device acts on ends. The virtual lift and
/// conveyor note it as they act on each command; a virtual battery draws its
/// work share until then.
pub type WorkUntil = std::sync::Arc<std::sync::Mutex<std::time::Instant>>;

/// The devices of a model, running.
pub struct Fitted {
    /// Each device's role, in declaration order.
    pub roles: Vec<DeviceRole>,
    /// The handles a simulation puts causes on them by.
    pub causes: Causes,
    /// The PIO module, when the model fits one.
    pub pio: Option<FittedPio>,
    /// The equipment a simulated robot works at, when it is simulated.
    pub sim: Option<SimPorts>,
    /// Its payload sensors, layer by layer.
    pub sensing: TransferSensing,
    /// Its reader of payload identifiers, when the model fits one.
    pub reader: Option<IdentifierReader>,
    /// Handed to the transfer device so the battery knows when it works.
    pub work_until: WorkUntil,
}

/// A PIO module, running.
pub struct FittedPio {
    /// The handshake's end of it.
    pub handle: PioHandle,
    /// The media it speaks.
    pub media: PioCapability,
}

/// The equipment a simulated robot works at. It stands apart from the PIO module:
/// a robot works ports through its transfer device whether or not a module talks
/// to them.
pub struct SimPorts {
    /// What puts the equipment of a task's port in front of the robot.
    pub set_up: PortSetUp,
    /// What puts a door on a task's route in front of it.
    pub set_up_door: DoorSetUp,
    /// Where its transfer device moves a payload: the port set up last.
    pub transfer_peer: TransferPeer,
    /// The same for the device of the slot it is asked for, on a robot of several.
    pub slot_peer: Box<dyn Fn() -> TransferPeer + Send>,
    /// The robot's lines as the equipment last saw them.
    pub robot_lines: std::sync::Arc<std::sync::atomic::AtomicU8>,
}

/// How often the PIO module reads its equipment, in ms: as often as the
/// handshake runs.
const PIO_CYCLE_MS: u64 = 20;

/// The device kind of the virtual safety scanner.
const VIRTUAL_SCANNER: &str = "virtual_safety_scanner";

/// The device kind of the virtual reader of payload identifiers.
const IDENTIFIER_READER: &str = "virtual_identifier_reader";

/// How often the virtual safety scanner reads and writes, in ms. A set asked for takes
/// up to two cycles to be confirmed, and the model's confirm timeout must outlast them
/// with room for a busy host. See ADR-108.
const SCANNER_CYCLE_MS: u64 = 20;

/// What a simulated robot's battery, charge contactor and PIO module share: the
/// charger the PIO module works at charges the battery through the contactor.
#[cfg(feature = "virtual")]
type Circuit = crate::sim_equipment::ChargeCircuit;
/// Nothing to share without virtual devices.
#[cfg(not(feature = "virtual"))]
#[derive(Default)]
struct Circuit {
    _nothing: (),
}

/// Assembles every device of `config` and runs it in `process`.
///
/// # Errors
/// [`FactoryError`] for a device it cannot assemble or the process refuses, and
/// [`FactoryError::Incomplete`] when the model selects field sets and no device is a
/// protective-stop device: no set would ever be confirmed and the robot would never
/// move.
pub fn attach_devices(
    process: &mut RobotProcess,
    config: &ModelConfig,
) -> Result<Fitted, FactoryError> {
    let mut roles = Vec::with_capacity(config.devices.len());
    let mut pio = None;
    let mut sensing = TransferSensing::default();
    let mut reader = None;
    let mut causes = Causes::default();
    let circuit = Circuit::default();
    let work_until = WorkUntil::new(std::sync::Mutex::new(std::time::Instant::now()));
    let equipment = simulated_equipment(config, &circuit, &mut causes)?;
    let mut on_main_contactor = Vec::new();
    for device in &config.devices {
        let boot = device_boot(device)?;
        if boot.rail == PowerRail::MainContactor {
            on_main_contactor.push(device.id.as_str());
        }
        process.set_device_boot(device.id.clone(), boot);
        let reconnect = reconnect(device)?;
        let task = |cycle_interval_ms| DeviceTaskConfig {
            device_id: device.id.clone(),
            cycle_interval_ms,
            reconnect: reconnect.clone(),
            auto_connect: true,
        };
        let simulated = || {
            equipment.as_ref().ok_or(FactoryError::Incomplete(
                "a virtual device needs the robot's simulated equipment",
            ))
        };
        match device.kind.as_str() {
            "virtual_pio" => {
                let fitted = (simulated()?, &mut causes);
                pio = Some(attach_pio(process, device, task(PIO_CYCLE_MS), fitted)?);
                roles.push(DeviceRole::Pio);
            }
            kind @ (PAYLOAD_SCAN | FORK_SEAT) => {
                let (layer, role) = if kind == PAYLOAD_SCAN {
                    (&mut sensing.before_entry, DeviceRole::PayloadScan)
                } else {
                    (&mut sensing.before_lift, DeviceRole::ForkSeat)
                };
                let fitted = (simulated()?, &mut causes, role);
                let reading = attach_payload_sensor(process, device, task(50), fitted)?;
                if layer.replace(reading).is_some() {
                    return Err(FactoryError::Attach {
                        device: device.id.clone(),
                        reason: format!("a second {role} sensor; a model has one per layer"),
                    });
                }
                roles.push(role);
            }
            IDENTIFIER_READER => {
                let fitted = (simulated()?, &mut causes, reader.as_ref());
                reader = Some(attach_identifier_reader(process, device, task(50), fitted)?);
                roles.push(DeviceRole::IdentifierReader);
            }
            kind => {
                let cycle_ms = if kind == VIRTUAL_SCANNER {
                    SCANNER_CYCLE_MS
                } else {
                    50
                };
                roles.push(attach_device(
                    process,
                    device,
                    task(cycle_ms),
                    (&circuit, &mut causes, &work_until),
                )?);
            }
        }
        // Read only where a protective-stop device is attached: anywhere else it
        // would be dropped without a word.
        if boot.self_test.is_some() && roles.last() != Some(&DeviceRole::ProtectiveStop) {
            return Err(FactoryError::InvalidParam {
                device: device.id.clone(),
                key: "self_test_s",
                expected: "a protective-stop device",
            });
        }
        let simulated = config.simulation.is_some();
        silence_at_boot(device, &causes, simulated)?;
        hold_reset_at_boot(device, &causes, simulated)?;
    }
    if !on_main_contactor.is_empty() && !roles.contains(&DeviceRole::Contactor) {
        tracing::warn!(
            "{}: power = \"main_contactor\", but no contactor device reports the main \
             contactor; the first-answer time counts from the start",
            on_main_contactor.join(", ")
        );
    }
    if config.safety_fields.is_some() && !roles.contains(&DeviceRole::ProtectiveStop) {
        return Err(FactoryError::Incomplete(
            "[safety_fields] needs a protective-stop device among [[devices]]",
        ));
    }
    Ok(Fitted {
        roles,
        causes,
        pio,
        sim: equipment.map(sim_ports),
        sensing,
        reader,
        work_until,
    })
}

/// Keeps a virtual device silent for the model's `silent_at_boot_s` (1 to 600) from
/// its fitting, as a device slow to come up after power-on: the robot waits for it
/// within its first-answer time and faults once that has passed. A drill's key, on a
/// model `simulated` only. See ADR-090.
///
/// # Errors
/// The key out of range, on a model not declared simulated or on a device that is not
/// virtual, or the thread that lets the device answer again unable to start.
fn silence_at_boot(
    section: &DeviceSection,
    causes: &Causes,
    simulated: bool,
) -> Result<(), FactoryError> {
    const KEY: &str = "silent_at_boot_s";
    if !section.params.contains_key(KEY) {
        return Ok(());
    }
    if !simulated {
        return Err(FactoryError::InvalidParam {
            device: section.id.clone(),
            key: KEY,
            expected: "a model that declares [simulation]",
        });
    }
    let seconds = u64::try_from(int_param(section, KEY, 0, 1..=600)?).unwrap_or(600);
    let not_virtual = || FactoryError::InvalidParam {
        device: section.id.clone(),
        key: KEY,
        expected: "a virtual device",
    };
    #[cfg(feature = "virtual")]
    {
        let silenced = causes
            .silence_at_boot(&section.id, std::time::Duration::from_secs(seconds))
            .map_err(|e| FactoryError::Attach {
                device: section.id.clone(),
                reason: format!("cannot time its boot silence: {e}"),
            })?;
        if silenced { Ok(()) } else { Err(not_virtual()) }
    }
    #[cfg(not(feature = "virtual"))]
    {
        let _ = (causes, seconds);
        Err(not_virtual())
    }
}

/// Holds a virtual system panel's reset button from the model's `reset_held_from_s`
/// (0 to 600) after its fitting for `reset_held_for_s` (1 to 60) and lets it go, as
/// a person at the robot would: a drill's long press with nobody at the panel, on a
/// model `simulated` only. A robot driven for real takes a system reset from it, and
/// with it ends its process. See ADR-090.
///
/// # Errors
/// One key without the other, either out of range, on a model not declared simulated
/// or on a device that is not a virtual system panel, or the thread that holds the
/// button unable to start.
fn hold_reset_at_boot(
    section: &DeviceSection,
    causes: &Causes,
    simulated: bool,
) -> Result<(), FactoryError> {
    const FROM: &str = "reset_held_from_s";
    const FOR: &str = "reset_held_for_s";
    let (from_given, for_given) = (
        section.params.contains_key(FROM),
        section.params.contains_key(FOR),
    );
    if !from_given && !for_given {
        return Ok(());
    }
    let invalid = |key: &'static str, expected: &'static str| FactoryError::InvalidParam {
        device: section.id.clone(),
        key,
        expected,
    };
    if !from_given || !for_given {
        let missing = if from_given { FOR } else { FROM };
        return Err(invalid(
            missing,
            "given with the other of reset_held_from_s and reset_held_for_s",
        ));
    }
    if !simulated {
        return Err(invalid(FROM, "a model that declares [simulation]"));
    }
    let from = u64::try_from(int_param(section, FROM, 0, 0..=600)?).unwrap_or(0);
    let held = u64::try_from(int_param(section, FOR, 0, 1..=60)?).unwrap_or(1);
    if section.kind != "virtual_system_panel" {
        return Err(invalid(FROM, "a virtual system panel"));
    }
    #[cfg(feature = "virtual")]
    {
        let held = causes
            .hold_reset_at_boot(
                std::time::Duration::from_secs(from),
                std::time::Duration::from_secs(held),
            )
            .map_err(|e| FactoryError::Attach {
                device: section.id.clone(),
                reason: format!("cannot time its reset hold: {e}"),
            })?;
        if held {
            Ok(())
        } else {
            Err(invalid(FROM, "a virtual system panel"))
        }
    }
    #[cfg(not(feature = "virtual"))]
    {
        let _ = (causes, from, held);
        Err(invalid(FROM, "a virtual system panel"))
    }
}

/// A payload sensor looking from the entry node, simulated.
const PAYLOAD_SCAN: &str = "virtual_payload_scan";
/// A payload sensor at the fork's root, simulated.
const FORK_SEAT: &str = "virtual_fork_seat";

/// The equipment a simulated robot works at: one for a model with a virtual PIO
/// module, payload sensor or transfer device, whose ports behave as the PIO
/// module's `scenario` says (`"normal"` when absent, or `"stall:N"`, `"error:N"`,
/// `"silent"`) and answer the module's `response_ms` late
/// ([`probe_handshake::sim::RESPONSE_MS`] when absent, `0` at once). A charger
/// set up for a charging step is wired into `circuit`.
///
/// # Errors
/// [`FactoryError::InvalidParam`] for a `scenario` or `response_ms` it cannot
/// read.
#[cfg(feature = "virtual")]
fn simulated_equipment(
    config: &ModelConfig,
    circuit: &Circuit,
    causes: &mut Causes,
) -> Result<Option<Equipment>, FactoryError> {
    let pio = config.devices.iter().find(|d| d.kind == "virtual_pio");
    let simulated = pio.is_some()
        || config.devices.iter().any(|d| {
            matches!(
                d.kind.as_str(),
                PAYLOAD_SCAN | FORK_SEAT | IDENTIFIER_READER
            )
        })
        || config
            .transfer_devices()
            .any(|(_, device)| device.kind.starts_with("virtual_"));
    if !simulated {
        return Ok(None);
    }
    let scenario = match pio.and_then(|d| d.params.get("scenario").map(|value| (d, value))) {
        None => probe_handshake::Scenario::Normal,
        Some((device, value)) => value.as_str().and_then(|s| s.parse().ok()).ok_or_else(|| {
            FactoryError::InvalidParam {
                device: device.id.clone(),
                key: "scenario",
                expected: "normal, stall:N, error:N, silent, misplaced or midway",
            }
        })?,
    };
    let late = i64::try_from(probe_handshake::sim::RESPONSE_MS).unwrap_or(i64::MAX);
    let response_ms = match pio {
        Some(device) => int_param(device, "response_ms", late, 0..=60_000)?,
        None => late,
    };
    let equipment = Equipment::new(scenario)
        .with_response_ms(response_ms.unsigned_abs())
        .charging(circuit.clone());
    if senses_every_load(config) {
        causes.equipment = Some(equipment.clone());
    }
    Ok(Some(equipment))
}

/// Nothing is simulated without virtual devices.
#[cfg(not(feature = "virtual"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the build with virtual devices can fail here"
)]
fn simulated_equipment(
    _config: &ModelConfig,
    _circuit: &Circuit,
    _causes: &mut Causes,
) -> Result<Option<Equipment>, FactoryError> {
    Ok(None)
}

/// The equipment a simulated robot works at.
#[cfg(feature = "virtual")]
type Equipment = crate::sim_equipment::SimulatedEquipment;
/// Never built without virtual devices.
#[cfg(not(feature = "virtual"))]
enum Equipment {}

/// What `equipment` sets up, and where a transfer device moves a payload there.
#[cfg(not(feature = "virtual"))]
#[expect(
    clippy::needless_pass_by_value,
    reason = "the build with virtual devices keeps the equipment"
)]
fn sim_ports(equipment: Equipment) -> SimPorts {
    match equipment {}
}

/// Assembles a simulated payload sensor reading `equipment`, fitted as `role` with
/// its link kept in `causes`, and runs it in `process`.
///
/// # Errors
/// [`FactoryError::Attach`] when the process refuses it.
#[cfg(feature = "virtual")]
fn attach_payload_sensor(
    process: &mut RobotProcess,
    section: &DeviceSection,
    task: DeviceTaskConfig,
    (equipment, causes, role): (&Equipment, &mut Causes, DeviceRole),
) -> Result<PayloadReading, FactoryError> {
    let sensor = equipment
        .payload_sensor(section.id.clone())
        .with_link(causes.link(&section.id, role));
    process
        .attach_payload_sensor(sensor, task)
        .map_err(|e| FactoryError::Attach {
            device: section.id.clone(),
            reason: e.to_string(),
        })
}

/// Stub when no virtual-device feature is compiled in.
///
/// # Errors
/// Always [`FactoryError::FeatureDisabled`].
#[cfg(not(feature = "virtual"))]
fn attach_payload_sensor(
    _process: &mut RobotProcess,
    section: &DeviceSection,
    _task: DeviceTaskConfig,
    _fitted: (&Equipment, &mut Causes, DeviceRole),
) -> Result<PayloadReading, FactoryError> {
    Err(FactoryError::FeatureDisabled {
        slot: "device",
        kind: section.kind.clone(),
        feature: "virtual",
    })
}

/// Assembles a simulated reader of payload identifiers, with what can go wrong with it
/// kept in `causes`, and runs it in `process`. It reads what its `sources` param lists,
/// every kind without one. `before` is the reader the model fitted already.
///
/// # Errors
/// [`FactoryError::InvalidParam`] for `sources` that name none or an unknown one, and
/// [`FactoryError::Attach`] for a second reader or when the process refuses it.
#[cfg(feature = "virtual")]
fn attach_identifier_reader(
    process: &mut RobotProcess,
    section: &DeviceSection,
    task: DeviceTaskConfig,
    (equipment, causes, before): (&Equipment, &mut Causes, Option<&IdentifierReader>),
) -> Result<IdentifierReader, FactoryError> {
    if before.is_some() {
        return Err(FactoryError::Attach {
            device: section.id.clone(),
            reason: "a second identifier reader; a model has one".into(),
        });
    }
    let wrong = crate::sim_equipment::reader::ReaderCause::default();
    causes.reader = Some(wrong.clone());
    let reader = equipment
        .identifier_reader(section.id.clone(), reader_sources(section)?)
        .with_causes(
            causes.link(&section.id, DeviceRole::IdentifierReader),
            wrong,
        );
    process
        .attach_identifier_reader(reader, task)
        .map_err(|e| FactoryError::Attach {
            device: section.id.clone(),
            reason: e.to_string(),
        })
}

/// The kinds of label the reader `section` reads.
#[cfg(feature = "virtual")]
fn reader_sources(
    section: &DeviceSection,
) -> Result<probe_device::IdentificationCapability, FactoryError> {
    use probe_device::IdentificationCapability as Reads;
    let Some(value) = section.params.get("sources") else {
        return Ok(Reads::all());
    };
    value
        .as_array()
        .filter(|kinds| !kinds.is_empty())
        .and_then(|kinds| {
            kinds.iter().try_fold(Reads::empty(), |all, kind| {
                let reads = match kind.as_str()? {
                    "barcode" => Reads::BARCODE,
                    "qr" => Reads::QR_CODE,
                    "rfid" => Reads::RFID,
                    "nfc" => Reads::NFC,
                    _ => return None,
                };
                Some(all | reads)
            })
        })
        .ok_or_else(|| FactoryError::InvalidParam {
            device: section.id.clone(),
            key: "sources",
            expected: "a list of \"barcode\", \"qr\", \"rfid\" and \"nfc\"",
        })
}

/// Stub when no virtual-device feature is compiled in.
///
/// # Errors
/// Always [`FactoryError::FeatureDisabled`].
#[cfg(not(feature = "virtual"))]
fn attach_identifier_reader(
    _process: &mut RobotProcess,
    section: &DeviceSection,
    _task: DeviceTaskConfig,
    _fitted: (&Equipment, &mut Causes, Option<&IdentifierReader>),
) -> Result<IdentifierReader, FactoryError> {
    Err(FactoryError::FeatureDisabled {
        slot: "device",
        kind: section.kind.clone(),
        feature: "virtual",
    })
}

/// What `equipment` sets up, and where a transfer device moves a payload there.
#[cfg(feature = "virtual")]
fn sim_ports(equipment: crate::sim_equipment::SimulatedEquipment) -> SimPorts {
    let transfer_peer = equipment.transfer_peer();
    let robot_lines = equipment.robot_lines();
    let doors = equipment.clone();
    let deck = equipment.clone();
    SimPorts {
        robot_lines,
        set_up: Box::new(move |step| equipment.set_up(step)),
        set_up_door: Box::new(move |pass| doors.set_up_door(pass)),
        transfer_peer,
        slot_peer: Box::new(move || deck.slot_peer()),
    }
}

/// Assembles a virtual PIO module, `type = "virtual_pio"`, and runs it in
/// `process`. It speaks the `media` listed (`"ir"`, `"rf"`; both when absent),
/// hears a radio peer after `pairing_reads` reads in reach (2 when absent), and
/// works at the port of `equipment` each task's step names. Its link is kept in
/// `causes`.
///
/// # Errors
/// [`FactoryError::InvalidParam`] for a param it cannot read, and
/// [`FactoryError::Attach`] when the process refuses a second PIO module.
#[cfg(feature = "virtual")]
fn attach_pio(
    process: &mut RobotProcess,
    section: &DeviceSection,
    task: DeviceTaskConfig,
    (equipment, causes): (&Equipment, &mut Causes),
) -> Result<FittedPio, FactoryError> {
    let media = pio_media(section)?;
    let pairing_reads = int_param(section, "pairing_reads", 2, 0..=50)?;
    let handle = process
        .attach_pio(
            probe_device_pio_virtual::VirtualPio::new(
                section.id.clone(),
                media,
                u32::try_from(pairing_reads).unwrap_or(u32::MAX),
                equipment.responder(),
            )
            .with_link(causes.link(&section.id, DeviceRole::Pio)),
            task,
        )
        .map_err(|e| FactoryError::Attach {
            device: section.id.clone(),
            reason: e.to_string(),
        })?;
    Ok(FittedPio { handle, media })
}

/// Stub when no virtual-device feature is compiled in.
///
/// # Errors
/// Always [`FactoryError::FeatureDisabled`].
#[cfg(not(feature = "virtual"))]
fn attach_pio(
    _process: &mut RobotProcess,
    section: &DeviceSection,
    _task: DeviceTaskConfig,
    _fitted: (&Equipment, &mut Causes),
) -> Result<FittedPio, FactoryError> {
    Err(FactoryError::FeatureDisabled {
        slot: "device",
        kind: section.kind.clone(),
        feature: "virtual",
    })
}

/// The `media` param of a PIO module: both when absent.
#[cfg(feature = "virtual")]
fn pio_media(section: &DeviceSection) -> Result<PioCapability, FactoryError> {
    let invalid = || FactoryError::InvalidParam {
        device: section.id.clone(),
        key: "media",
        expected: "a list of \"ir\" and \"rf\"",
    };
    let Some(value) = section.params.get("media") else {
        return Ok(PioCapability::IR | PioCapability::RF);
    };
    let mut media = PioCapability::empty();
    for medium in value.as_array().ok_or_else(invalid)? {
        media = media
            | match medium.as_str() {
                Some("ir") => PioCapability::IR,
                Some("rf") => PioCapability::RF,
                _ => return Err(invalid()),
            };
    }
    if media == PioCapability::empty() {
        return Err(invalid());
    }
    Ok(media)
}

/// Whether every slot the robot carries a payload in has a load sensor of its own:
/// with one that has none, the robot cannot tell that it carries nothing.
#[must_use]
pub fn senses_every_load(config: &ModelConfig) -> bool {
    let mut devices = config.transfer_devices().peekable();
    devices.peek().is_some() && devices.all(|(_, device)| senses_load(device))
}

/// Whether a payload sensor looks into a port that trades no signals from the entry node of
/// its dock.
#[must_use]
pub fn looks_into_ports(config: &ModelConfig) -> bool {
    let mut devices = config.devices.iter();
    devices.any(|device| device.kind == PAYLOAD_SCAN)
}

/// Whether the transfer device `section` names has a load sensor of its own,
/// which tells the fleet whether the robot carries a payload: a virtual conveyor
/// always, a virtual lift when it says `load_sensor = true`.
#[must_use]
pub fn senses_load(section: &AttachmentSection) -> bool {
    match section.kind.as_str() {
        "virtual_conveyor" => true,
        "virtual_lift" => section
            .params
            .get("load_sensor")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
        _ => false,
    }
}

/// Whether the transfer device `section` names is a lift that goes to a height and
/// says how high it stands, as a fork needs.
#[must_use]
pub fn lifts(section: &AttachmentSection) -> bool {
    section.kind == "virtual_lift"
}

/// The share of its full draw a virtual battery drains standing, when its model
/// names none: a computer, scanners and controllers drawing about 2 A against
/// the 20 A or so of a robot driving flat out on a 48 V pack (assumed values, to
/// be measured on a real one).
#[cfg(feature = "virtual")]
const IDLE_SHARE: f64 = 0.1;

/// The speed at which a virtual battery drains its full draw, m/s, when its model
/// names none: the development robots' top speed.
#[cfg(feature = "virtual")]
const FULL_DRAW_MPS: f64 = 1.5;

/// The share of its full draw a virtual battery drains while the transfer device
/// moves, when its model names none, added to what driving draws: a lift or
/// conveyor motor of about 10 A against the 20 A of driving flat out (assumed
/// values, to be measured on a real one).
#[cfg(feature = "virtual")]
const WORK_SHARE: f64 = 0.5;

/// The metres of travel a turn on the spot draws as much as, per radian: half a
/// development robot's wheelbase, its wheels' path round its centre.
#[cfg(feature = "virtual")]
const TURN_DRAW_M: f64 = 0.25;

/// How hard a simulated robot works its virtual battery: the speed its odometry
/// measured over the last tick, turning included, over the speed it draws its
/// full current at, and its work share while the transfer device moves. The motion it reads is the runtime's latest; a virtual
/// device's alone, a real pack reporting its own current.
#[cfg(feature = "virtual")]
#[derive(Debug)]
struct DrivingLoad {
    motion: tokio::sync::watch::Receiver<probe_runtime::control_thread::MotionSample>,
    full_mps: f64,
    work_until: WorkUntil,
    work_share: f64,
}

#[cfg(feature = "virtual")]
impl probe_device_bms_virtual::Load for DrivingLoad {
    fn share(&mut self) -> f32 {
        let v = self.motion.borrow().velocity;
        let travel = v.omega.abs().mul_add(TURN_DRAW_M, v.vx.hypot(v.vy));
        let working = self
            .work_until
            .lock()
            .is_ok_and(|until| std::time::Instant::now() < *until);
        let work = if working { self.work_share } else { 0.0 };
        #[allow(clippy::cast_possible_truncation, reason = "a share in [0, 1]")]
        let share = (travel / self.full_mps + work).min(1.0) as f32;
        share
    }
}

/// Assembles the device `section` names and runs it in `process`, attached to the
/// safety thread its port feeds. A virtual battery charges, and a virtual
/// contactor bank's charge contactor connects it, through `circuit`. Its link, and
/// whatever else a simulation puts causes on it by, go into `causes`.
///
/// # Errors
/// [`FactoryError`] if the selector is unknown or its feature is disabled, a parameter
/// has the wrong type or value, or the process refuses the device (a second device of
/// the same role, or a protective-stop device without what the model's field sets need).
#[cfg(feature = "virtual")]
fn attach_device(
    process: &mut RobotProcess,
    section: &DeviceSection,
    task: DeviceTaskConfig,
    (circuit, causes, work_until): (&Circuit, &mut Causes, &WorkUntil),
) -> Result<DeviceRole, FactoryError> {
    let refused = |e: probe_runtime::RuntimeError| FactoryError::Attach {
        device: section.id.clone(),
        reason: e.to_string(),
    };
    let id = section.id.as_str();
    match section.kind.as_str() {
        "virtual_battery" => {
            let cause = causes.bms.get_or_insert_default().clone();
            let motion = process.async_handle.motion_rx.clone();
            let load = (motion, std::sync::Arc::clone(work_until));
            let battery = virtual_battery(section, load, circuit)?
                .with_cause(cause)
                .with_link(causes.link(id, DeviceRole::Bms));
            process.attach_bms(battery, task).map_err(refused)?;
            Ok(DeviceRole::Bms)
        }
        "virtual_contactor" => {
            let cause = causes.contactor.get_or_insert_default().clone();
            let bank = virtual_contactor(section, circuit)?
                .with_cause(cause)
                .with_link(causes.link(id, DeviceRole::Contactor));
            process.attach_contactor(bank, task).map_err(refused)?;
            Ok(DeviceRole::Contactor)
        }
        VIRTUAL_SCANNER => {
            let cause = causes.scanner.get_or_insert_default().clone();
            let world = causes.scanner_world.get_or_insert_default().clone();
            let scanner = virtual_scanner(section)?
                .with_cause(cause)
                .with_world(world)
                .with_link(causes.link(id, DeviceRole::ProtectiveStop));
            process
                .attach_safety_scanner(scanner, task)
                .map_err(refused)?;
            Ok(DeviceRole::ProtectiveStop)
        }
        "virtual_operating_switch" => {
            let position = switch_position(section)?;
            let switch = probe_device_operating_switch_virtual::VirtualOperatingSwitch::new(
                section.id.clone(),
                position,
            )
            .with_link(causes.link(id, DeviceRole::OperatingSwitch));
            causes.switch = Some((switch.lever(), position));
            process
                .attach_operating_switch(switch, task)
                .map_err(refused)?;
            Ok(DeviceRole::OperatingSwitch)
        }
        "virtual_brake" => {
            let cause = causes.brake.get_or_insert_default().clone();
            let brake = virtual_brake(section)?
                .with_cause(cause)
                .with_link(causes.link(id, DeviceRole::Brake));
            process.attach_brake(brake, task).map_err(refused)?;
            Ok(DeviceRole::Brake)
        }
        "virtual_system_panel" => {
            let button = causes.panel.get_or_insert_default().clone();
            let panel = probe_device_system_panel_virtual::VirtualSystemPanel::new(
                section.id.clone(),
                button,
            )
            .with_link(causes.link(id, DeviceRole::SystemPanel));
            process.attach_system_panel(panel, task).map_err(refused)?;
            Ok(DeviceRole::SystemPanel)
        }
        "virtual_imu" => {
            let tilt = causes.tilt.get_or_insert_default().clone();
            let imu = probe_device_imu_virtual::VirtualImu::new(section.id.clone(), tilt)
                .with_link(causes.link(id, DeviceRole::Imu));
            process.attach_imu(imu, task).map_err(refused)?;
            Ok(DeviceRole::Imu)
        }
        "virtual_indicator" => {
            let indicator =
                probe_device_indicator_virtual::VirtualIndicator::new(section.id.clone())
                    .with_link(causes.link(id, DeviceRole::Indicator));
            process.attach_indicator(indicator, task).map_err(refused)?;
            Ok(DeviceRole::Indicator)
        }
        other => Err(FactoryError::UnknownKind {
            slot: "device",
            kind: other.to_string(),
        }),
    }
}

/// Stub when no virtual-device feature is compiled in: every device kind is
/// unavailable.
///
/// # Errors
/// Always [`FactoryError::FeatureDisabled`].
#[cfg(not(feature = "virtual"))]
fn attach_device(
    _process: &mut RobotProcess,
    section: &DeviceSection,
    _task: DeviceTaskConfig,
    _fitted: (&Circuit, &mut Causes, &WorkUntil),
) -> Result<DeviceRole, FactoryError> {
    Err(FactoryError::FeatureDisabled {
        slot: "device",
        kind: section.kind.clone(),
        feature: "virtual",
    })
}

/// The virtual battery `section` describes, drained as hard as `load` (the
/// robot's motion and when its transfer device stops moving) says the robot works
/// and charged through `circuit`.
#[cfg(feature = "virtual")]
fn virtual_battery(
    section: &DeviceSection,
    (motion, work_until): (
        tokio::sync::watch::Receiver<probe_runtime::control_thread::MotionSample>,
        WorkUntil,
    ),
    circuit: &Circuit,
) -> Result<probe_device_bms_virtual::VirtualBattery, FactoryError> {
    let soc = ratio_param(section, "initial_soc", 0.9)?;
    let drain = ratio_param(section, "drain_per_cycle", 0.000_01)?;
    let charge = ratio_param(section, "charge_per_cycle", drain)?;
    let idle = ratio_param(section, "idle_drain_per_cycle", drain * IDLE_SHARE)?;
    let full_mps = positive_param(section, "full_draw_mps", FULL_DRAW_MPS)?;
    let work_share = ratio_param(section, "work_share", WORK_SHARE)?;
    #[allow(clippy::cast_possible_truncation)]
    // RATIONALE: SOC / drain / charge are [0, 1] ratios; the f64→f32
    // narrowing for the VirtualBattery API loses no meaningful precision.
    let battery =
        probe_device_bms_virtual::VirtualBattery::new(section.id.clone(), soc as f32, drain as f32)
            .with_charge_rate(charge as f32)
            .with_supply(Box::new(circuit.supply()))
            .with_load(
                Box::new(DrivingLoad {
                    motion,
                    full_mps,
                    work_until,
                    work_share,
                }),
                idle as f32,
            );
    Ok(match battery_capacity_ah_of(section)? {
        Some(capacity) => battery.with_capacity(capacity),
        None => battery,
    })
}

/// The virtual brake bank `section` describes.
#[cfg(feature = "virtual")]
fn virtual_brake(
    section: &DeviceSection,
) -> Result<probe_device_brake_virtual::VirtualBrakeBank, FactoryError> {
    let brakes = int_param(section, "brakes", 2, 1..=8)?;
    let transition_cycles = int_param(section, "transition_cycles", 2, 0..=100)?;
    let brake = probe_device_brake_virtual::VirtualBrakeBank::new(
        section.id.clone(),
        u8::try_from(brakes).unwrap_or(u8::MAX),
        u32::try_from(transition_cycles).unwrap_or(u32::MAX),
    );
    Ok(if bool_param(section, "stuck_released", false)? {
        brake.stuck_released()
    } else {
        brake
    })
}

#[cfg(feature = "virtual")]
/// The virtual contactor bank `section` describes, closing the charge circuit of
/// `circuit`.
fn virtual_contactor(
    section: &DeviceSection,
    circuit: &Circuit,
) -> Result<probe_device_contactor_virtual::VirtualContactorBank, FactoryError> {
    let transition_cycles = int_param(section, "transition_cycles", 4, 1..=100)?;
    let mut bank = probe_device_contactor_virtual::VirtualContactorBank::new(
        section.id.clone(),
        u32::try_from(transition_cycles).unwrap_or(u32::MAX),
    )
    .with_charge_mirror(circuit.contactor());
    if bool_param(section, "main_welded", false)? {
        bank = bank.welded_main();
    }
    if bool_param(section, "aux_feedback", false)? {
        bank = bank.with_aux_feedback();
    }
    if bool_param(section, "charge_aux_hangs", false)? {
        bank = bank.charge_aux_hangs();
    }
    Ok(bank)
}

/// The virtual safety scanner `section` describes: its self test passes, fails with
/// `self_test_fails`, or reports nothing with `self_test_silent`, not both.
#[cfg(feature = "virtual")]
fn virtual_scanner(
    section: &DeviceSection,
) -> Result<probe_device_safety_scanner_virtual::VirtualSafetyScanner, FactoryError> {
    let mut scanner = probe_device_safety_scanner_virtual::VirtualSafetyScanner::new(
        section.id.clone(),
        bool_param(section, "speed_monitoring", false)?,
    );
    let fails = bool_param(section, "self_test_fails", false)?;
    let silent = bool_param(section, "self_test_silent", false)?;
    if fails && silent {
        return Err(FactoryError::InvalidParam {
            device: section.id.clone(),
            key: "self_test_silent",
            expected: "false where self_test_fails is true",
        });
    }
    if fails {
        scanner = scanner.failing_self_test();
    }
    if silent {
        scanner = scanner.silent_self_test();
    }
    Ok(scanner)
}

/// Reads a boolean param, `default` when absent. Unlike [`float_param`] a value of
/// another type is an error: these params decide what a safety device declares.
#[cfg(feature = "virtual")]
fn bool_param(
    section: &DeviceSection,
    key: &'static str,
    default: bool,
) -> Result<bool, FactoryError> {
    match section.params.get(key) {
        None => Ok(default),
        Some(value) => value.as_bool().ok_or_else(|| FactoryError::InvalidParam {
            device: section.id.clone(),
            key,
            expected: "true or false",
        }),
    }
}

/// Reads a ratio param in `[0, 1]`, `default` when absent.
#[cfg(feature = "virtual")]
fn ratio_param(
    section: &DeviceSection,
    key: &'static str,
    default: f64,
) -> Result<f64, FactoryError> {
    let ratio = |n: f64| (0.0..=1.0).contains(&n);
    Ok(number_param(section, key, ratio, "a number from 0 to 1")?.unwrap_or(default))
}

/// Reads a positive number param, `default` when absent.
#[cfg(feature = "virtual")]
fn positive_param(
    section: &DeviceSection,
    key: &'static str,
    default: f64,
) -> Result<f64, FactoryError> {
    let positive = |n: f64| n.is_finite() && n > 0.0;
    Ok(number_param(section, key, positive, "a positive number")?.unwrap_or(default))
}

/// How a device starts up, as the model sets it: `first_answer_s` (1 to 600) over its
/// driver's own time, `power`, `"control"` (the default) or `"main_contactor"`, and, on
/// a protective-stop device, `self_test_s` (1 to 600) over its driver's time for its
/// self test's result.
fn device_boot(section: &DeviceSection) -> Result<DeviceBoot, FactoryError> {
    let seconds = |key: &'static str| -> Result<_, FactoryError> {
        Ok(match section.params.get(key) {
            None => None,
            Some(_) => Some(std::time::Duration::from_secs(
                u64::try_from(int_param(section, key, 0, 1..=600)?).unwrap_or(600),
            )),
        })
    };
    let first_answer = seconds("first_answer_s")?;
    let self_test = seconds("self_test_s")?;
    let rail = match section.params.get("power") {
        None => PowerRail::Control,
        Some(value) => match value.as_str() {
            Some("control") => PowerRail::Control,
            Some("main_contactor") => PowerRail::MainContactor,
            _ => {
                return Err(FactoryError::InvalidParam {
                    device: section.id.clone(),
                    key: "power",
                    expected: "\"control\" or \"main_contactor\"",
                });
            }
        },
    };
    Ok(DeviceBoot {
        first_answer,
        rail,
        self_test,
    })
}

/// A device's reconnection policy: the defaults, with `request_retries` (0 to 10) from
/// the model when it sets one.
fn reconnect(section: &DeviceSection) -> Result<ReconnectConfig, FactoryError> {
    let defaults = ReconnectConfig::default();
    let retries = int_param(
        section,
        "request_retries",
        defaults.request_retries.into(),
        0..=10,
    )?;
    Ok(ReconnectConfig {
        request_retries: u32::try_from(retries).unwrap_or(defaults.request_retries),
        ..defaults
    })
}

/// Reads an integer param within `range`, `default` when absent.
fn int_param(
    section: &DeviceSection,
    key: &'static str,
    default: i64,
    range: std::ops::RangeInclusive<i64>,
) -> Result<i64, FactoryError> {
    let expected = || FactoryError::InvalidParam {
        device: section.id.clone(),
        key,
        expected: "a whole number in range",
    };
    match section.params.get(key) {
        None => Ok(default),
        Some(value) => value
            .as_integer()
            .filter(|n| range.contains(n))
            .ok_or_else(expected),
    }
}

/// The `position` param of an operating switch, `"automatic"` when absent.
#[cfg(feature = "virtual")]
fn switch_position(section: &DeviceSection) -> Result<probe_device::SwitchPosition, FactoryError> {
    use probe_device::SwitchPosition;
    let invalid = || FactoryError::InvalidParam {
        device: section.id.clone(),
        key: "position",
        expected: "\"automatic\", \"manual\" or \"maintenance\"",
    };
    match section.params.get("position") {
        None => Ok(SwitchPosition::Automatic),
        Some(value) => match value.as_str().ok_or_else(invalid)? {
            "automatic" => Ok(SwitchPosition::Automatic),
            "manual" => Ok(SwitchPosition::Manual),
            "maintenance" => Ok(SwitchPosition::Maintenance),
            _ => Err(invalid()),
        },
    }
}

// ── AttachmentFactory ────────────────────────────────────────────────────

/// Builds a Direct-Control attachment sub-runtime from an attachment section.
/// `transfer_peer` is where a virtual device moves its payload. A virtual lift with
/// a load sensor carries one as a fork; it moves it to and from a port only for a
/// model whose fork's top stands `fork_lowered_mm` above the floor at its down
/// end-stop, which places the port's load surface on the lift.
///
/// # Errors
/// [`FactoryError`] if the selector is unknown or its feature is disabled.
pub fn build_attachment(
    section: &AttachmentSection,
    transfer_peer: Option<TransferPeer>,
    fork_lowered_mm: Option<i32>,
    work_until: Option<WorkUntil>,
) -> Result<AttachmentRuntime, FactoryError> {
    #[cfg(not(feature = "virtual"))]
    drop((transfer_peer, fork_lowered_mm, work_until));
    #[cfg(feature = "virtual")]
    let invalid = |key, expected| FactoryError::InvalidParam {
        device: section.id.clone(),
        key,
        expected,
    };
    #[cfg(feature = "virtual")]
    let loaded = match section.params.get("loaded") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or_else(|| invalid("loaded", "true or false"))?,
    };
    #[cfg(feature = "virtual")]
    let (port, carried) = match transfer_peer {
        Some(peer) => (Some(peer.port), peer.carried),
        None => (None, std::sync::Arc::default()),
    };
    #[cfg(feature = "virtual")]
    carried.store(loaded, std::sync::atomic::Ordering::Release);
    // How late a virtual device acts on a command: its own default when absent,
    // `0` at once. See ADR-108.
    #[cfg(feature = "virtual")]
    let response = |default: u64| match section.params.get("response_ms") {
        None => Ok(std::time::Duration::from_millis(default)),
        Some(value) => value
            .as_integer()
            .and_then(|ms| u64::try_from(ms).ok())
            .filter(|ms| *ms <= 60_000)
            .map(std::time::Duration::from_millis)
            .ok_or_else(|| invalid("response_ms", "a whole number of ms from 0 to 60000")),
    };
    match section.kind.as_str() {
        #[cfg(feature = "virtual")]
        "virtual_lift" => {
            let rate = float_param(&section.params, "rate_m_s", 0.1);
            let up = float_param(&section.params, "up_limit_m", 1.0);
            let mut lift =
                probe_attachment_lift_virtual::VirtualLift::new(section.id.clone(), rate, up)
                    .with_response(response(probe_attachment_lift_virtual::RESPONSE_MS)?)
                    .with_work_until(work_until);
            if senses_load(section) {
                lift = lift.with_payload(
                    carried,
                    match port {
                        Some(port) => Box::new(move || {
                            port().map(|side| {
                                let surface = side
                                    .surface_mm
                                    .zip(fork_lowered_mm)
                                    .map(|(mm, lowered)| f64::from(mm - lowered) / 1000.0);
                                (side.material, surface)
                            })
                        }),
                        None => Box::new(|| None),
                    },
                );
            }
            Ok(AttachmentRuntime::lift(section.id.clone(), lift))
        }
        #[cfg(feature = "virtual")]
        "virtual_conveyor" => {
            let transfer_ms = match section.params.get("transfer_ms") {
                None => 2_000,
                Some(value) => value
                    .as_integer()
                    .and_then(|ms| u64::try_from(ms).ok())
                    .filter(|ms| (1..=600_000).contains(ms))
                    .ok_or_else(|| {
                        invalid("transfer_ms", "a whole number of ms from 1 to 600000")
                    })?,
            };
            Ok(AttachmentRuntime::conveyor(
                section.id.clone(),
                probe_attachment_conveyor_virtual::VirtualConveyor::new(
                    section.id.clone(),
                    transfer_ms,
                    carried,
                    match port {
                        Some(port) => Box::new(move || port().map(|side| side.material)),
                        None => Box::new(|| None),
                    },
                )
                .with_response(response(probe_attachment_conveyor_virtual::RESPONSE_MS)?)
                .with_work_until(work_until),
            ))
        }
        #[cfg(not(feature = "virtual"))]
        "virtual_lift" | "virtual_conveyor" => Err(FactoryError::FeatureDisabled {
            slot: "attachment",
            kind: section.kind.clone(),
            feature: "virtual",
        }),
        other => Err(FactoryError::UnknownKind {
            slot: "attachment",
            kind: other.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(kind: &str) -> AlgoChoice {
        AlgoChoice {
            kind: kind.to_string(),
            source: None,
            initial_pose_timeout_s: None,
        }
    }

    #[test]
    fn a_simulated_localization_replaces_the_configured_one() {
        let simulated = |level, start| {
            Some(SimulationSection {
                level,
                start,
                steer_fault: None,
            })
        };
        let localization = localization_for(
            &choice("reflector"),
            simulated(SimulationLevel::Localization, None),
        )
        .unwrap();
        assert_eq!(localization.0.name(), "SimLocalization");
        let err = localization_for(
            &choice("reflector"),
            simulated(SimulationLevel::Sensor, None),
        )
        .err()
        .expect("sensor-level simulation is refused");
        assert!(err.to_string().contains("not implemented yet"), "{err}");
        let (_, lost) = localization_for(&choice("stub"), None).unwrap();
        assert!(
            lost.is_none(),
            "a real robot is never made to lose its place"
        );
    }

    #[test]
    fn localization_stub_and_unknown() {
        assert!(
            !build_localization(&choice("stub"))
                .unwrap()
                .name()
                .is_empty()
        );
        // `Box<dyn LocalizationPort>` is not Debug, so match instead of unwrap_err.
        assert!(matches!(
            build_localization(&choice("nope")),
            Err(FactoryError::UnknownKind {
                slot: "localization",
                ..
            })
        ));
    }

    #[cfg(feature = "reflector")]
    #[test]
    fn localization_reflector_assembles() {
        // Reflector strategy builds without panicking and reports its name.
        let port = build_localization(&choice("reflector")).unwrap();
        assert!(!port.name().is_empty());
    }

    #[test]
    fn navigation_and_perception_stub() {
        assert!(build_navigation(&choice("stub")).is_ok());
        assert!(build_perception(&choice("stub")).is_ok());
        assert!(build_navigation(&choice("mppi")).is_err());
    }

    #[cfg(feature = "virtual")]
    const SAFETY_FIELDS: &str = r#"
[safety_fields]
speed_guard = "GUARD"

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

    /// A model with nothing to test at start-up beyond what it always checks.
    #[cfg(feature = "virtual")]
    const NO_SELF_TEST: &str = "[self_test]\nbrake = \"none\"\nbrake_release_test = false\nmain_contactor = \"none\"\nlocalization_motion = \"none\"\n";

    /// A model with `devices` (TOML) and, when `guard` is given, field sets guarded by it.
    #[cfg(feature = "virtual")]
    fn model(devices: &str, guard: Option<&str>) -> ModelConfig {
        let fields = guard.map_or(String::new(), |g| SAFETY_FIELDS.replace("GUARD", g));
        ModelConfig::from_toml_str(&format!(
            "[robot]\nname = \"m\"\n{NO_SELF_TEST}{devices}\n{fields}"
        ))
        .unwrap()
    }

    #[cfg(feature = "virtual")]
    const SCANNER: &str = "[[devices]]\nid = \"scan\"\ntype = \"virtual_safety_scanner\"\n";

    #[cfg(feature = "virtual")]
    const SWITCH: &str = "[[devices]]\nid = \"switch\"\ntype = \"virtual_operating_switch\"\n";

    #[cfg(feature = "virtual")]
    const BRAKE: &str = "[[devices]]\nid = \"brake\"\ntype = \"virtual_brake\"\n";

    /// How long a test waits for a spawned robot to reach a state before it counts the
    /// robot as stuck. Starting takes a few seconds of wall clock (the start warning
    /// alone is two), and a shared runner that starves the robot's threads can take
    /// twice that, so the bound only tells a stuck robot from a slow one.
    #[cfg(feature = "virtual")]
    const STUCK_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

    #[cfg(feature = "virtual")]
    const CONTACTOR: &str = "[[devices]]\nid = \"mc\"\ntype = \"virtual_contactor\"\n";

    /// The process `robot-serve` would spawn for `config`, on stub algorithms.
    #[cfg(feature = "virtual")]
    fn spawn(config: &ModelConfig) -> RobotProcess {
        use probe_fleet_interface::types::{Capabilities, capability};

        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let (kinematics, wheelbase) = config.kinematics().unwrap();
        let robot = probe_robot::runtime::RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps)
            .with_kinematics(kinematics, wheelbase);
        let mut process_config = probe_runtime::RobotProcessConfig::new(robot)
            .with_brakes_without_regen(config.brakes_without_regen())
            .with_battery_temperature(config.battery_temperature().unwrap());
        if takes_battery_from_device(config) {
            process_config = process_config.with_battery_from_device();
        }
        if let Some(sets) = config.field_sets().unwrap() {
            process_config = process_config.with_field_sets(sets);
        }
        process_config = process_config
            .with_start_warning(config.start_warning().unwrap())
            .with_blocked_danger_ms(config.blocked_danger_ms())
            .with_leg_tuning(config.leg_tuning().unwrap());
        RobotProcess::spawn(
            process_config,
            Box::new(StubLocalization::new(Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        )
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_default_model_assembles() {
        let cfg = ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml"))
            .expect("default model config parses");
        let mut process = spawn(&cfg);
        assert_eq!(
            attach_devices(&mut process, &cfg).unwrap().roles,
            vec![DeviceRole::Bms]
        );
        let att = cfg.attachment.expect("attachment section present");
        let rt = build_attachment(&att, None, None, None).unwrap();
        assert_eq!(rt.attachment_type(), probe_attachment::AttachmentType::Lift);
    }

    /// A virtual transfer device acts on its commands `response_ms` late: a whole
    /// number of ms up to a minute, `0` at once, and its own default when absent.
    #[cfg(feature = "virtual")]
    #[test]
    fn a_virtual_attachment_reads_its_response_time() {
        let cfg = ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml"))
            .expect("default model config parses");
        let lift = cfg.attachment.expect("attachment section present");
        let mut conveyor = lift.clone();
        conveyor.kind = "virtual_conveyor".into();
        for section in [lift, conveyor] {
            assert!(
                build_attachment(&section, None, None, None).is_ok(),
                "absent"
            );
            for (ms, fits) in [(0, true), (60_000, true), (-1, false), (60_001, false)] {
                let mut section = section.clone();
                section
                    .params
                    .insert("response_ms".into(), toml::Value::Integer(ms));
                match build_attachment(&section, None, None, None) {
                    Ok(_) => assert!(fits, "{} took {ms}", section.kind),
                    Err(e) => {
                        assert!(!fits, "{} refused {ms}", section.kind);
                        assert!(
                            matches!(
                                e,
                                FactoryError::InvalidParam {
                                    key: "response_ms",
                                    ..
                                }
                            ),
                            "{e:?}"
                        );
                    }
                }
            }
        }
    }

    /// A robot works ports through its transfer device whether or not a PIO module
    /// talks to them: a simulated one has its equipment without one.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_simulated_transfer_device_has_its_equipment_without_a_pio_module() {
        let cfg = ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml"))
            .expect("default model config parses");
        let mut process = spawn(&cfg);
        let fitted = attach_devices(&mut process, &cfg).unwrap();
        assert!(fitted.pio.is_none());
        assert!(fitted.sim.is_some(), "the lift's equipment is simulated");

        let bare = model(BRAKE, None);
        let mut process = spawn(&bare);
        assert!(
            attach_devices(&mut process, &bare).unwrap().sim.is_none(),
            "nothing to work ports with"
        );
    }

    /// A model declares what it senses of a port's payload by the sensors it fits,
    /// one per layer.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn payload_sensors_fill_the_layer_their_kind_names_once_each() {
        const SCAN: &str = "[[devices]]\nid = \"tip\"\ntype = \"virtual_payload_scan\"\n";
        const SEAT: &str = "[[devices]]\nid = \"seat\"\ntype = \"virtual_fork_seat\"\n";

        let cfg = model(&format!("{SCAN}{SEAT}"), None);
        let mut process = spawn(&cfg);
        let fitted = attach_devices(&mut process, &cfg).unwrap();
        assert_eq!(
            fitted.roles,
            vec![DeviceRole::PayloadScan, DeviceRole::ForkSeat]
        );
        assert!(fitted.sensing.before_entry.is_some() && fitted.sensing.before_lift.is_some());
        assert!(fitted.sim.is_some(), "they read the simulated equipment");

        let cfg = model(SEAT, None);
        let mut process = spawn(&cfg);
        let fitted = attach_devices(&mut process, &cfg).unwrap();
        assert!(fitted.sensing.before_entry.is_none() && fitted.sensing.before_lift.is_some());

        let twice = model(&format!("{SCAN}{}", SCAN.replace("tip", "cam")), None);
        let mut process = spawn(&twice);
        assert!(matches!(
            attach_devices(&mut process, &twice),
            Err(FactoryError::Attach { device, .. }) if device == "cam"
        ));
    }

    /// A model fits one reader of payload identifiers, reading what it says it does.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_fits_one_identifier_reader_with_the_sources_it_names() {
        use probe_device::IdentificationCapability as Reads;
        const READER: &str = "[[devices]]\nid = \"reader\"\ntype = \"virtual_identifier_reader\"\n";

        for (sources, reads) in [
            ("", Some(Reads::all())),
            (
                "sources = [\"barcode\", \"rfid\"]\n",
                Some(Reads::BARCODE | Reads::RFID),
            ),
            ("sources = [\"smell\"]\n", None),
            ("sources = []\n", None),
            ("sources = \"qr\"\n", None),
        ] {
            let cfg = model(&format!("{READER}{sources}"), None);
            let mut process = spawn(&cfg);
            match (attach_devices(&mut process, &cfg), reads) {
                (Ok(fitted), Some(reads)) => {
                    assert_eq!(fitted.roles, vec![DeviceRole::IdentifierReader]);
                    assert_eq!(fitted.reader.unwrap().capabilities(), reads);
                }
                (Err(FactoryError::InvalidParam { key: "sources", .. }), None) => {}
                (fitted, _) => panic!("{sources:?}: {:?}", fitted.map(|f| f.roles)),
            }
        }

        let twice = model(
            &format!("{READER}{}", READER.replace("\"reader", "\"other")),
            None,
        );
        let mut process = spawn(&twice);
        assert!(matches!(
            attach_devices(&mut process, &twice),
            Err(FactoryError::Attach { device, .. }) if device == "other"
        ));
    }

    /// The development stack's fork robot checks a rack that trades no signals at
    /// both layers, reads the payloads it takes on, and fits an IMU.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_development_fork_model_fits_a_payload_sensor_at_each_layer_and_a_reader() {
        let cfg =
            ModelConfig::from_toml_str(include_str!("../../../deploy/robot-sim/dev-fork.toml"))
                .unwrap();
        let mut process = spawn(&cfg);
        let fitted = attach_devices(&mut process, &cfg).unwrap();
        assert!(fitted.sensing.before_entry.is_some() && fitted.sensing.before_lift.is_some());
        assert!(fitted.pio.is_some() && fitted.reader.is_some());
        assert!(fitted.roles.contains(&DeviceRole::Imu));
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_virtual_robot_warns_before_its_first_automatic_start() {
        use probe_robot::alarm::codes;

        let lamp = "[[devices]]\nid = \"lamp\"\ntype = \"virtual_indicator\"\n";
        let warning = "[start_warning]\nstandstill_s = 10.0\nwarning_s = 1.5\n";
        let cfg = model(&format!("{SWITCH}{BRAKE}{lamp}{warning}"), None);
        let mut process = spawn(&cfg);
        assert_eq!(
            attach_devices(&mut process, &cfg).unwrap().roles,
            vec![
                DeviceRole::OperatingSwitch,
                DeviceRole::Brake,
                DeviceRole::Indicator
            ]
        );
        process
            .send_command(probe_runtime::ControlCommand::Initialize)
            .await
            .unwrap();
        let mut duty = process.async_handle.duty_rx.clone();
        tokio::time::timeout(
            STUCK_AFTER,
            duty.wait_for(|d| d.run == probe_robot::RobotRunState::Idle),
        )
        .await
        .expect("never idle")
        .unwrap();
        let asked = std::time::Instant::now();
        process
            .send_command(probe_runtime::ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                released: None,
            })
            .await
            .unwrap();

        // Still through the 1.5 s warning, then the brake, then under way.
        let mut motion = process.async_handle.motion_rx.clone();
        tokio::time::timeout(STUCK_AFTER, motion.wait_for(|m| m.speed >= 1e-6))
            .await
            .expect("never started")
            .unwrap();
        let started = asked.elapsed();
        assert!(
            started >= std::time::Duration::from_millis(1_400),
            "started {started:?} after the ask, inside the warning"
        );
        assert!(
            !process
                .async_handle
                .alarms_rx
                .borrow()
                .contains(codes::INDICATOR_COMM_LOSS)
        );
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn virtual_safety_devices_let_the_robot_drive_within_the_confirmed_field_set() {
        let cfg = model(&format!("{SCANNER}{SWITCH}{BRAKE}"), Some("software"));
        let mut process = spawn(&cfg);
        assert_eq!(
            attach_devices(&mut process, &cfg).unwrap().roles,
            vec![
                DeviceRole::ProtectiveStop,
                DeviceRole::OperatingSwitch,
                DeviceRole::Brake
            ]
        );
        assert!(
            process
                .async_handle
                .set_operating_switch(probe_device::SwitchPosition::Manual)
                .is_err(),
            "the switch device sets the mode"
        );

        process
            .send_command(probe_runtime::ControlCommand::Initialize)
            .await
            .unwrap();
        let mut duty = process.async_handle.duty_rx.clone();
        tokio::time::timeout(
            STUCK_AFTER,
            duty.wait_for(|d| d.run == probe_robot::RobotRunState::Idle),
        )
        .await
        .expect("never idle")
        .unwrap();
        process
            .send_command(probe_runtime::ControlCommand::StartNavigation {
                task_id: uuid::Uuid::new_v4(),
                waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                released: None,
            })
            .await
            .unwrap();

        // Unconfirmed, or on a brake that is not released yet, the robot does not move;
        // the forward set, once confirmed, lets it drive, and no faster than its 0.8 m/s.
        let mut motion = process.async_handle.motion_rx.clone();
        tokio::time::timeout(STUCK_AFTER, motion.wait_for(|m| m.speed >= 0.5))
            .await
            .expect("never drove on the forward set")
            .unwrap();
        let mut peak = 0.0_f64;
        for _ in 0..25 {
            peak = peak.max(process.async_handle.motion_rx.borrow().speed);
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(peak <= 0.8 + 1e-9, "never above the set's speed: {peak}");
    }

    /// A virtual battery's load is the speed the robot's odometry measured, a
    /// turn on the spot counted as travel, over the speed it draws its full
    /// current at, and its work share while the transfer device moves; a robot
    /// standing idle draws none of it.
    #[cfg(feature = "virtual")]
    #[test]
    fn a_virtual_batterys_load_is_the_speed_the_robot_measures() {
        use probe_device_bms_virtual::Load;
        use probe_robot::types::RobotVelocity;
        use probe_runtime::control_thread::MotionSample;
        let (tx, motion) = tokio::sync::watch::channel(MotionSample::REST);
        let work_until = WorkUntil::new(std::sync::Mutex::new(std::time::Instant::now()));
        let mut load = DrivingLoad {
            motion,
            full_mps: 1.5,
            work_until: std::sync::Arc::clone(&work_until),
            work_share: 0.4,
        };
        let working = |on: bool| {
            let now = std::time::Instant::now();
            *work_until.lock().unwrap() = if on {
                now + std::time::Duration::from_mins(1)
            } else {
                now
            };
        };
        working(true);
        assert!(
            (load.share() - 0.4).abs() < 1e-6,
            "standing while the lift moves"
        );
        tx.send_replace(MotionSample {
            velocity: RobotVelocity {
                vx: 1.2,
                vy: 0.0,
                omega: 0.0,
            },
            ..MotionSample::REST
        });
        assert!(
            (load.share() - 1.0).abs() < 1e-6,
            "no more than full with driving"
        );
        tx.send_replace(MotionSample::REST);
        working(false);
        let at = |vx: f64, omega: f64| MotionSample {
            velocity: RobotVelocity { vx, vy: 0.0, omega },
            ..MotionSample::REST
        };
        assert!(load.share().abs() < 1e-9, "standing");
        tx.send_replace(at(0.75, 0.0));
        assert!((load.share() - 0.5).abs() < 1e-6);
        tx.send_replace(at(0.0, -3.0));
        assert!((load.share() - 0.5).abs() < 1e-6, "turning on the spot");
        tx.send_replace(at(3.0, 0.0));
        assert!((load.share() - 1.0).abs() < 1e-6, "no more than full");
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_virtual_battery_is_the_bms_the_safety_thread_grades() {
        use probe_robot::alarm::codes;

        // 12 % is in the warning band (at most 15 %, above 8 %).
        let cfg = model(
            "[[devices]]\nid = \"bat\"\ntype = \"virtual_battery\"\n\
             initial_soc = 0.12\ndrain_per_cycle = 0\n",
            None,
        );
        assert!(takes_battery_from_device(&cfg));
        let mut process = spawn(&cfg);
        assert_eq!(
            attach_devices(&mut process, &cfg).unwrap().roles,
            vec![DeviceRole::Bms]
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !process
            .async_handle
            .alarms_rx
            .borrow()
            .contains(codes::BATTERY_SOC_WARNING)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "the device's charge never reached the safety thread"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    #[cfg(feature = "virtual")]
    #[test]
    fn the_battery_capacity_is_the_bms_devices_and_must_be_positive() {
        let battery = |extra: &str| {
            model(
                &format!("[[devices]]\nid = \"bat\"\ntype = \"virtual_battery\"\n{extra}"),
                None,
            )
        };
        assert_eq!(battery_capacity_ah(&battery("")).unwrap(), None);
        assert_eq!(
            battery_capacity_ah(&battery("capacity_ah = 105.5\n")).unwrap(),
            Some(105.5)
        );
        assert_eq!(
            battery_capacity_ah(&battery("capacity_ah = 80\n")).unwrap(),
            Some(80.0)
        );
        assert!(matches!(
            battery_capacity_ah(&battery("capacity_ah = 0\n")),
            Err(FactoryError::InvalidParam {
                key: "capacity_ah",
                ..
            })
        ));
        assert_eq!(battery_capacity_ah(&model("", None)).unwrap(), None);
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_virtual_contactor_bank_is_watched_and_its_plc_cuts_on_a_full_stop() {
        use probe_robot::alarm::codes;

        let cfg = model(CONTACTOR, None);
        let mut process = spawn(&cfg);
        assert_eq!(
            attach_devices(&mut process, &cfg).unwrap().roles,
            vec![DeviceRole::Contactor]
        );
        // Silent for longer than its watch allows, it would be raised; a powered bank
        // raises nothing.
        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
        let alarms = *process.async_handle.alarms_rx.borrow();
        for code in [
            codes::CONTACTOR_CONTROLLER_COMM_LOSS,
            codes::CONTACTOR_WELD_DETECTED,
            codes::INTERLOCK_CHARGE_CONTACTOR_CONDUCTING,
            codes::CONTACTOR_MAIN_OPEN,
        ] {
            assert!(!alarms.contains(code), "{code:?}");
        }

        // A full stop asks the bank's PLC for the cut; a reset that clears it lets the
        // PLC precharge and close the contactor again.
        let main_open_until = async |process: &RobotProcess, open: bool| {
            for _ in 0..100 {
                if process
                    .async_handle
                    .alarms_rx
                    .borrow()
                    .contains(codes::CONTACTOR_MAIN_OPEN)
                    == open
                {
                    return true;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            false
        };
        process
            .send_command(probe_runtime::ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(main_open_until(&process, true).await, "cut");
        process
            .send_command(probe_runtime::ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        assert!(main_open_until(&process, false).await, "closed again");
    }

    /// Waits up to five seconds for `holds`.
    #[cfg(feature = "virtual")]
    async fn until(holds: impl Fn() -> bool) -> bool {
        for _ in 0..100 {
            if holds() {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        false
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_charge_contactor_closes_on_request_without_latching_and_a_full_stop_opens_it() {
        use probe_robot::alarm::codes;

        let cfg = model(CONTACTOR, None);
        let mut process = spawn(&cfg);
        attach_devices(&mut process, &cfg).unwrap();
        let charge = process.charge_contactor().unwrap();
        let alarms = || *process.async_handle.alarms_rx.borrow();
        let settled = std::time::Duration::from_millis(
            probe_runtime::safety_thread::CHARGE_RELEASE_GRACE_MS + 500,
        );

        charge.want(true);
        assert!(until(|| charge.conducting()).await, "closed on request");
        tokio::time::sleep(settled).await;
        for code in [
            codes::INTERLOCK_CHARGE_CONTACTOR_CONDUCTING,
            codes::STOP_LATCHED,
        ] {
            assert!(!alarms().contains(code), "a charge raises no {code:?}");
        }

        charge.want(false);
        assert!(until(|| !charge.conducting()).await, "opened when let go");
        tokio::time::sleep(settled).await;
        for code in [
            codes::INTERLOCK_CHARGE_CONTACTOR_CONDUCTING,
            codes::STOP_LATCHED,
        ] {
            assert!(!alarms().contains(code), "letting go raises no {code:?}");
        }

        charge.want(true);
        assert!(until(|| charge.conducting()).await);
        process
            .send_command(probe_runtime::ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(until(|| !charge.conducting()).await, "a full stop opens it");
        assert!(!charge.requested());
        process
            .send_command(probe_runtime::ControlCommand::ClearEmergencyStop { through: None })
            .await
            .unwrap();
        assert!(
            until(|| !alarms().contains(codes::STOP_LATCHED)).await,
            "reset"
        );
        tokio::time::sleep(settled).await;
        assert!(!charge.conducting(), "a reset does not close it again");
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn devices_the_model_cannot_use_stop_the_start() {
        let attach = |devices: &str, guard: Option<&str>| {
            let cfg = model(devices, guard);
            let mut process = spawn(&cfg);
            attach_devices(&mut process, &cfg).map(|fitted| fitted.roles)
        };

        assert!(matches!(
            attach(SWITCH, Some("software")).unwrap_err(),
            FactoryError::Incomplete(_)
        ));
        assert!(matches!(
            attach(SCANNER, Some("safety_controller")).unwrap_err(),
            FactoryError::Attach { .. }
        ));
        let monitoring = format!("{SCANNER}speed_monitoring = true\n");
        assert_eq!(
            attach(&monitoring, Some("safety_controller")).unwrap(),
            vec![DeviceRole::ProtectiveStop]
        );
        let two = SCANNER.replace("\"scan\"", "\"scan2\"");
        assert!(matches!(
            attach(&format!("{SCANNER}{two}"), None).unwrap_err(),
            FactoryError::Attach { .. }
        ));

        assert!(matches!(
            attach(&format!("{SCANNER}speed_monitoring = \"yes\"\n"), None).unwrap_err(),
            FactoryError::InvalidParam {
                key: "speed_monitoring",
                ..
            }
        ));
        assert!(matches!(
            attach(&format!("{SWITCH}position = \"auto\"\n"), None).unwrap_err(),
            FactoryError::InvalidParam {
                key: "position",
                ..
            }
        ));
        let battery = "[[devices]]\nid = \"bat\"\ntype = \"virtual_battery\"\n";
        assert!(matches!(
            attach(&format!("{battery}initial_soc = 1.5\n"), None).unwrap_err(),
            FactoryError::InvalidParam {
                key: "initial_soc",
                ..
            }
        ));
        assert!(matches!(
            attach(&format!("{battery}drain_per_cycle = \"fast\"\n"), None).unwrap_err(),
            FactoryError::InvalidParam {
                key: "drain_per_cycle",
                ..
            }
        ));
        assert!(matches!(
            attach(&format!("{BRAKE}brakes = 0\n"), None).unwrap_err(),
            FactoryError::InvalidParam { key: "brakes", .. }
        ));
        let pio = "[[devices]]\nid = \"pio\"\ntype = \"virtual_pio\"\n";
        for bad in ["-1", "60001", "\"200\""] {
            assert!(
                matches!(
                    attach(&format!("{pio}response_ms = {bad}\n"), None).unwrap_err(),
                    FactoryError::InvalidParam {
                        key: "response_ms",
                        ..
                    }
                ),
                "{bad}"
            );
        }
        assert!(attach(&format!("{pio}response_ms = 200\n"), None).is_ok());
        assert!(matches!(
            attach(&format!("{BRAKE}request_retries = 11\n"), None).unwrap_err(),
            FactoryError::InvalidParam {
                key: "request_retries",
                ..
            }
        ));
        assert!(matches!(
            attach(&format!("{BRAKE}{BRAKE}"), None).unwrap_err(),
            FactoryError::Attach { .. }
        ));
        assert!(matches!(
            attach(&format!("{CONTACTOR}{CONTACTOR}"), None).unwrap_err(),
            FactoryError::Attach { .. }
        ));
        assert!(matches!(
            attach("[[devices]]\nid = \"d\"\ntype = \"mystery\"\n", None).unwrap_err(),
            FactoryError::UnknownKind { slot: "device", .. }
        ));
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_virtual_system_panel_is_fitted_once() {
        let attach = |devices: &str| {
            let cfg = model(devices, None);
            let mut process = spawn(&cfg);
            attach_devices(&mut process, &cfg).map(|fitted| fitted.roles)
        };
        let panel = "[[devices]]
id = \"panel\"
type = \"virtual_system_panel\"
";
        assert_eq!(attach(panel).unwrap(), vec![DeviceRole::SystemPanel]);
        assert!(matches!(
            attach(&format!(
                "{panel}[[devices]]
id = \"panel-2\"
type = \"virtual_system_panel\"
"
            ))
            .unwrap_err(),
            FactoryError::Attach { .. }
        ));
    }

    /// A self-test time is the protective-stop device's: on any other device it would
    /// do nothing, and is refused. A virtual scanner fails its self test or reports no
    /// result, not both.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_self_test_time_and_a_silent_self_test_are_a_scanner_s() {
        let attach = |devices: &str| {
            let cfg = model(devices, None);
            let mut process = spawn(&cfg);
            attach_devices(&mut process, &cfg).map(|fitted| fitted.roles)
        };
        assert_eq!(
            attach(&format!(
                "{SCANNER}self_test_s = 30\nself_test_silent = true\n"
            ))
            .unwrap(),
            vec![DeviceRole::ProtectiveStop]
        );
        assert!(matches!(
            attach(&format!("{BRAKE}self_test_s = 30\n")).unwrap_err(),
            FactoryError::InvalidParam {
                key: "self_test_s",
                ..
            }
        ));
        assert!(matches!(
            attach(&format!(
                "{SCANNER}self_test_fails = true\nself_test_silent = true\n"
            ))
            .unwrap_err(),
            FactoryError::InvalidParam {
                key: "self_test_silent",
                ..
            }
        ));
    }

    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_virtual_imu_is_fitted_once() {
        let attach = |devices: &str| {
            let cfg = model(devices, None);
            let mut process = spawn(&cfg);
            attach_devices(&mut process, &cfg).map(|fitted| fitted.roles)
        };
        let imu = "[[devices]]
id = \"imu\"
type = \"virtual_imu\"
";
        assert_eq!(attach(imu).unwrap(), vec![DeviceRole::Imu]);
        assert!(matches!(
            attach(&format!(
                "{imu}[[devices]]
id = \"imu-2\"
type = \"virtual_imu\"
"
            ))
            .unwrap_err(),
            FactoryError::Attach { .. }
        ));
    }

    /// A virtual device the model keeps silent at boot answers no request for that
    /// many seconds from its fitting and then answers, as a device slow to come up
    /// after power-on; the key is a virtual device's, and 1 to 600 s.
    #[cfg(feature = "virtual")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_silent_at_boot_answers_once_its_seconds_are_up() {
        use probe_device_link_virtual::LinkState;
        // A drill's key: only on a model declared simulated.
        let fit_on = |devices: &str, simulation: &str| {
            let cfg = ModelConfig::from_toml_str(&format!(
                "[robot]\nname = \"m\"\n{NO_SELF_TEST}{simulation}{devices}"
            ))
            .unwrap();
            let mut process = spawn(&cfg);
            attach_devices(&mut process, &cfg).map(|fitted| fitted.causes)
        };
        let fit = |devices: &str| fit_on(devices, "[simulation]\nlevel = \"localization\"\n");
        assert!(matches!(
            fit_on(&format!("{BRAKE}silent_at_boot_s = 1\n"), "").unwrap_err(),
            FactoryError::InvalidParam {
                key: "silent_at_boot_s",
                ..
            }
        ));
        let started = std::time::Instant::now();
        let causes = fit(&format!("{BRAKE}silent_at_boot_s = 1\n")).unwrap();
        let link = causes.link_of("brake").expect("the brake's link");
        assert_eq!(link.state(), LinkState::Silent);
        while link.state() == LinkState::Silent {
            assert!(started.elapsed() < STUCK_AFTER, "it never answered");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(link.state(), LinkState::Up);
        assert!(started.elapsed() >= std::time::Duration::from_secs(1));

        let unsilenced = fit(BRAKE).unwrap();
        assert_eq!(unsilenced.link_of("brake").unwrap().state(), LinkState::Up);
        for seconds in [0, 601] {
            assert!(matches!(
                fit(&format!("{BRAKE}silent_at_boot_s = {seconds}\n")).unwrap_err(),
                FactoryError::InvalidParam {
                    key: "silent_at_boot_s",
                    ..
                }
            ));
        }
    }

    #[cfg(feature = "virtual")]
    #[test]
    fn a_device_starts_up_as_its_model_says() {
        let boot = |devices: &str| device_boot(&model(devices, None).devices[0]);
        assert_eq!(boot(BRAKE).unwrap(), DeviceBoot::default());
        assert_eq!(
            boot(&format!(
                "{BRAKE}first_answer_s = 90
power = \"main_contactor\"
"
            ))
            .unwrap(),
            DeviceBoot {
                first_answer: Some(std::time::Duration::from_secs(90)),
                rail: PowerRail::MainContactor,
                self_test: None,
            }
        );
        assert_eq!(
            boot(&format!(
                "{SCANNER}self_test_s = 30
"
            ))
            .unwrap()
            .self_test,
            Some(std::time::Duration::from_secs(30))
        );
        assert!(matches!(
            boot(&format!(
                "{SCANNER}self_test_s = 601
"
            ))
            .unwrap_err(),
            FactoryError::InvalidParam {
                key: "self_test_s",
                ..
            }
        ));
        assert!(matches!(
            boot(&format!(
                "{BRAKE}first_answer_s = 0
"
            ))
            .unwrap_err(),
            FactoryError::InvalidParam {
                key: "first_answer_s",
                ..
            }
        ));
        assert!(matches!(
            boot(&format!(
                "{BRAKE}power = \"battery\"
"
            ))
            .unwrap_err(),
            FactoryError::InvalidParam { key: "power", .. }
        ));
    }

    #[cfg(feature = "virtual")]
    #[test]
    fn a_device_is_requested_again_as_often_as_its_model_says() {
        let retries = |devices: &str| {
            reconnect(&model(devices, None).devices[0])
                .unwrap()
                .request_retries
        };
        assert_eq!(retries(BRAKE), ReconnectConfig::default().request_retries);
        assert_eq!(retries(&format!("{BRAKE}request_retries = 0\n")), 0);
        assert_eq!(retries(&format!("{BRAKE}request_retries = 10\n")), 10);
    }
}
