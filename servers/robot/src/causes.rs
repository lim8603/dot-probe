//! The causes a simulation puts inside a virtual robot's body, and what a person does at
//! it: the reset at its panel, and a payload moved by hand. See ADR-101.
//!
//! A cause goes in only as the input of a virtual device: the scanner reports its
//! E-Stop pressed, the BMS a fault, a device stops answering. The runtime and the
//! fleet see what the devices report and nothing else, so what a cause leads to is
//! the real alarm, safety state and recovery. Fixing a cause takes it away, and the
//! devices report normal again; whether an alarm goes down then is its catalog
//! entry's to say. A stop that latches waits for the reset, which is a separate
//! act: a press of the panel's reset button.
//!
//! [`Causes`] holds one robot's handles on its devices, as the factory fits them.
//! [`CauseBoard`] keeps the causes standing on the robot, each until it is fixed.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use probe_device::SwitchPosition;
use probe_device_bms_virtual::{BmsCause, BmsFault};
use probe_device_brake_virtual::BrakeCause;
use probe_device_contactor_virtual::ContactorCause;
use probe_device_imu_virtual::Tilt;
use probe_device_link_virtual::{LinkCause, LinkState};
use probe_device_operating_switch_virtual::SwitchLever;
use probe_device_safety_scanner_virtual::{Field, ScannerCause, ScannerWorld};
use probe_device_system_panel_virtual::PanelButton;
use serde_json::{Map, Value, json};

use crate::fleet_link::{CapFault, CapFaultHandle};

use crate::factory::DeviceRole;
use crate::sim_equipment::reader::{Misses, ReaderCause};
use crate::sim_equipment::{MovedTo, SimulatedEquipment};
use crate::sim_localization::PlaceLost;

/// How long a reset holds the panel's button down: several of the panel's cycles,
/// and well short of the long press that would ask for a system reset.
pub const RESET_PRESS: Duration = Duration::from_millis(300);

/// How long a press, let go, waits for the panel to read its release: many of the
/// panel's cycles. A panel not read in that time is not being read, and the next
/// press finds the button busy instead.
const RELEASE_READ_WITHIN: Duration = Duration::from_secs(1);

/// A cause inside a robot's body.
#[derive(Debug, Clone, PartialEq)]
pub enum Cause {
    /// The E-Stop input wired to the protective-stop device is pressed.
    EstopPressed,
    /// A field of the protective-stop device reports a breach with nothing in it.
    FieldBreach(Field),
    /// The brakes do not hold, whatever they are sent.
    BrakeStuckReleased,
    /// The main contactor's contacts are welded: a cut leaves it closed.
    ContactorWelded,
    /// The BMS reports a fault.
    BmsFault(BmsFault),
    /// The BMS sends no frames.
    BmsSilent,
    /// The device of this id answers no request.
    DeviceSilent(String),
    /// The device of this id has no link: it drops off and every connect fails.
    DeviceDisconnected(String),
    /// The operating switch is turned to this position.
    SwitchPosition(SwitchPosition),
    /// The robot loses its place, until a person tells it one near where it stands or the
    /// cause is fixed.
    PlaceLost,
    /// The robot leans by this roll, in degrees.
    Tilt(f64),
    /// The robot's link to the fleet's broker is lost, the way [`LinkLoss`] says.
    FleetLinkLost(LinkLoss),
    /// The BMS reads its `SoC` this far, `(0, 1]`, above the pack's, with no
    /// charge behind it.
    SocJump(f64),
    /// The charger powers the pack but no current flows: the BMS reads charging,
    /// no current, and a `SoC` that does not rise.
    ChargerNoCurrent,
    /// The robot fails the fleet's flow cap the way [`CapFault`] says. Not a
    /// device's input: no device stands for the robot's heeding the fleet, so
    /// this one cause goes in the robot's fleet link itself.
    SpeedCapUnheeded(CapFault),
    /// The identifier reader's reads find nothing: this many, after which it reads
    /// again by itself, or all of them for `None`.
    ScanUnreadable(Option<u32>),
    /// The identifier reader reads every payload as this one.
    ScanOtherId(String),
}

/// How a robot's link to the fleet's broker is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkLoss {
    /// Cut, as a cable pulled: the connection drops at once and no new one gets
    /// through. The robot finds it lost at once.
    Cut,
    /// Silent, as a wireless link fades: connections stay open and new ones are
    /// taken, but nothing passes either way. The robot finds it lost only when
    /// its keep-alive goes unanswered, and what was held back passes intact if
    /// the link comes back first, as TCP's retransmits carry it.
    Silent,
    /// Deaf, as a wireless link whose way down to the robot fades while its way
    /// up holds: the robot's reports reach the fleet, but nothing the fleet sends
    /// reaches the robot, its keep-alive answers included, and what was held back
    /// passes intact if the link comes back first.
    Deaf,
}

/// The robot's relayed link to the fleet's broker, as the relay reads it.
#[derive(Debug, Clone, Default)]
pub struct FleetLink {
    /// The cause on both ways.
    pub both: LinkCause,
    /// The cause on the way down to the robot alone, read over `both`.
    pub down: LinkCause,
}

/// Every cause name, in the order a robot lists the ones it takes.
pub const CAUSE_NAMES: [&str; 17] = [
    "estop_pressed",
    "field_breach",
    "brake_stuck_released",
    "contactor_welded",
    "bms_fault",
    "bms_silent",
    "device_silent",
    "device_disconnected",
    "switch_position",
    "place_lost",
    "tilt",
    "fleet_link_lost",
    "soc_jump",
    "charger_no_current",
    "speed_cap_unheeded",
    "scan_unreadable",
    "scan_other_id",
];

/// Why a cause was not put on a robot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CauseError {
    /// No such cause name.
    Unknown(String),
    /// Its parameters are missing, unknown or out of range.
    Params(String),
    /// The robot's model has no device the cause acts on.
    NoDevice(String),
    /// The device is held by another act: a press while another holds the panel's
    /// button.
    Busy(String),
}

impl std::fmt::Display for CauseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(name) => write!(f, "no cause `{name}`"),
            Self::Params(why) | Self::NoDevice(why) | Self::Busy(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for CauseError {}

impl Cause {
    /// The cause `name` with the parameters in `params`, a JSON object (`null` for
    /// none). Keys it does not know are refused.
    ///
    /// # Errors
    /// [`CauseError::Unknown`] for a name not in [`CAUSE_NAMES`], and
    /// [`CauseError::Params`] for parameters it cannot take.
    pub fn parse(name: &str, params: &Value) -> Result<Self, CauseError> {
        let empty = Map::new();
        let params = match params {
            Value::Null => &empty,
            Value::Object(map) => map,
            _ => return Err(CauseError::Params("parameters are a JSON object".into())),
        };
        let cause = match name {
            "estop_pressed" => Self::EstopPressed,
            "field_breach" => Self::FieldBreach(match text(params, "field")? {
                "protective" => Field::Protective,
                "warning" => Field::Warning,
                other => return Err(bad("field", other, "protective or warning")),
            }),
            "brake_stuck_released" => Self::BrakeStuckReleased,
            "contactor_welded" => Self::ContactorWelded,
            "bms_fault" => Self::BmsFault(match text(params, "kind")? {
                "over_temperature" => BmsFault::OverTemperature,
                "cell_voltage" => BmsFault::CellVoltage,
                "sensor_fault" => BmsFault::SensorFault,
                other => {
                    return Err(bad(
                        "kind",
                        other,
                        "over_temperature, cell_voltage or sensor_fault",
                    ));
                }
            }),
            "bms_silent" => Self::BmsSilent,
            "device_silent" => Self::DeviceSilent(text(params, "device")?.to_owned()),
            "device_disconnected" => Self::DeviceDisconnected(text(params, "device")?.to_owned()),
            "switch_position" => Self::SwitchPosition(match text(params, "position")? {
                "auto" => SwitchPosition::Automatic,
                "manual" => SwitchPosition::Manual,
                "maintenance" => SwitchPosition::Maintenance,
                other => return Err(bad("position", other, "auto, manual or maintenance")),
            }),
            "place_lost" => Self::PlaceLost,
            "tilt" => {
                let roll = params
                    .get("roll_deg")
                    .and_then(Value::as_f64)
                    .filter(|roll| roll.is_finite() && roll.abs() <= 90.0)
                    .ok_or_else(|| {
                        CauseError::Params("roll_deg is a number of degrees within ±90".into())
                    })?;
                Self::Tilt(roll)
            }
            "fleet_link_lost" => Self::FleetLinkLost(match params.get("mode") {
                None => LinkLoss::Cut,
                Some(_) => match text(params, "mode")? {
                    "cut" => LinkLoss::Cut,
                    "silent" => LinkLoss::Silent,
                    "deaf" => LinkLoss::Deaf,
                    other => return Err(bad("mode", other, "cut, silent or deaf")),
                },
            }),
            "soc_jump" => {
                let by = params
                    .get("by")
                    .and_then(Value::as_f64)
                    .filter(|by| *by > 0.0 && *by <= 1.0)
                    .ok_or_else(|| {
                        CauseError::Params("`by` is a share of the charge within (0, 1]".into())
                    })?;
                Self::SocJump(by)
            }
            "charger_no_current" => Self::ChargerNoCurrent,
            "speed_cap_unheeded" => Self::SpeedCapUnheeded(match params.get("mode") {
                None => CapFault::Echoed,
                Some(_) => match text(params, "mode")? {
                    "echoed" => CapFault::Echoed,
                    "silent" => CapFault::Silent,
                    other => return Err(bad("mode", other, "echoed or silent")),
                },
            }),
            "scan_unreadable" => Self::ScanUnreadable(times(params)?),
            "scan_other_id" => match text(params, "id")? {
                "" => return Err(bad("id", "", "an identifier")),
                id => Self::ScanOtherId(id.to_owned()),
            },
            other => return Err(CauseError::Unknown(other.to_owned())),
        };
        let known = cause.param_keys();
        if let Some(key) = params.keys().find(|key| !known.contains(&key.as_str())) {
            return Err(CauseError::Params(format!("`{name}` takes no `{key}`")));
        }
        Ok(cause)
    }

    /// Its name, as [`CAUSE_NAMES`] lists it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::EstopPressed => "estop_pressed",
            Self::FieldBreach(_) => "field_breach",
            Self::BrakeStuckReleased => "brake_stuck_released",
            Self::ContactorWelded => "contactor_welded",
            Self::BmsFault(_) => "bms_fault",
            Self::BmsSilent => "bms_silent",
            Self::DeviceSilent(_) => "device_silent",
            Self::DeviceDisconnected(_) => "device_disconnected",
            Self::SwitchPosition(_) => "switch_position",
            Self::PlaceLost => "place_lost",
            Self::Tilt(_) => "tilt",
            Self::FleetLinkLost(_) => "fleet_link_lost",
            Self::SocJump(_) => "soc_jump",
            Self::ChargerNoCurrent => "charger_no_current",
            Self::SpeedCapUnheeded(_) => "speed_cap_unheeded",
            Self::ScanUnreadable(_) => "scan_unreadable",
            Self::ScanOtherId(_) => "scan_other_id",
        }
    }

    /// Its parameters as [`Cause::parse`] takes them.
    #[must_use]
    pub fn params(&self) -> Value {
        match self {
            Self::EstopPressed
            | Self::BrakeStuckReleased
            | Self::ContactorWelded
            | Self::BmsSilent
            | Self::ChargerNoCurrent
            | Self::PlaceLost
            | Self::ScanUnreadable(None)
            | Self::FleetLinkLost(LinkLoss::Cut) => json!({}),
            Self::FleetLinkLost(LinkLoss::Silent) | Self::SpeedCapUnheeded(CapFault::Silent) => {
                json!({ "mode": "silent" })
            }
            Self::FleetLinkLost(LinkLoss::Deaf) => json!({ "mode": "deaf" }),
            Self::FieldBreach(field) => json!({ "field": match field {
                Field::Protective => "protective",
                Field::Warning => "warning",
            }}),
            Self::BmsFault(kind) => json!({ "kind": match kind {
                BmsFault::OverTemperature => "over_temperature",
                BmsFault::CellVoltage => "cell_voltage",
                BmsFault::SensorFault => "sensor_fault",
            }}),
            Self::DeviceSilent(device) | Self::DeviceDisconnected(device) => {
                json!({ "device": device })
            }
            Self::SwitchPosition(position) => json!({ "position": match position {
                SwitchPosition::Automatic => "auto",
                SwitchPosition::Manual => "manual",
                SwitchPosition::Maintenance => "maintenance",
            }}),
            Self::Tilt(roll) => json!({ "roll_deg": roll }),
            Self::SocJump(by) => json!({ "by": by }),
            Self::ScanUnreadable(Some(times)) => json!({ "times": times }),
            Self::ScanOtherId(id) => json!({ "id": id }),
            Self::SpeedCapUnheeded(CapFault::Echoed) => json!({ "mode": "echoed" }),
        }
    }

    fn param_keys(&self) -> &'static [&'static str] {
        match self {
            Self::FieldBreach(_) => &["field"],
            Self::BmsFault(_) => &["kind"],
            Self::DeviceSilent(_) | Self::DeviceDisconnected(_) => &["device"],
            Self::SwitchPosition(_) => &["position"],
            Self::Tilt(_) => &["roll_deg"],
            Self::FleetLinkLost(_) | Self::SpeedCapUnheeded(_) => &["mode"],
            Self::SocJump(_) => &["by"],
            Self::ScanUnreadable(_) => &["times"],
            Self::ScanOtherId(_) => &["id"],
            _ => &[],
        }
    }
}

/// How many times a cause goes on for, `times` in `params`; `None` until it is fixed.
fn times(params: &Map<String, Value>) -> Result<Option<u32>, CauseError> {
    let Some(times) = params.get("times") else {
        return Ok(None);
    };
    times
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .map(Some)
        .ok_or_else(|| CauseError::Params("`times` is a whole number from 1".into()))
}

fn text<'a>(params: &'a Map<String, Value>, key: &str) -> Result<&'a str, CauseError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| CauseError::Params(format!("`{key}` is a string")))
}

fn bad(key: &str, value: &str, expected: &str) -> CauseError {
    CauseError::Params(format!("`{key}` = `{value}`: expected {expected}"))
}

/// A device's link, as the factory fitted it.
#[derive(Debug, Clone)]
struct DeviceLink {
    id: String,
    role: DeviceRole,
    link: LinkCause,
}

/// One robot's handles on its virtual devices, as the factory fits them. A device
/// the model does not have leaves its handle out.
#[derive(Debug, Clone, Default)]
pub struct Causes {
    links: Vec<DeviceLink>,
    pub(crate) scanner: Option<ScannerCause>,
    /// What the simulated world puts in the scanner's fields.
    pub(crate) scanner_world: Option<ScannerWorld>,
    pub(crate) brake: Option<BrakeCause>,
    pub(crate) contactor: Option<ContactorCause>,
    pub(crate) bms: Option<BmsCause>,
    /// The lever, and the position the model built the switch at.
    pub(crate) switch: Option<(SwitchLever, SwitchPosition)>,
    pub(crate) panel: Option<PanelButton>,
    pub(crate) tilt: Option<Tilt>,
    pub(crate) reader: Option<ReaderCause>,
    /// The equipment it works at, where its transfer device senses a payload.
    pub(crate) equipment: Option<SimulatedEquipment>,
    /// The way to have the robot lose its place, where its localization is simulated.
    place_lost: Option<PlaceLost>,
    /// The robot's link to the fleet's broker, where whatever runs the robot relays
    /// that link and can cut it.
    fleet_link: Option<FleetLink>,
    /// The way to have the robot fail the fleet's flow cap, where whatever runs
    /// the robot reaches its fleet link.
    cap_fault: Option<CapFaultHandle>,
}

impl Causes {
    /// A new link for the device `id` fitted as `role`, kept here.
    pub(crate) fn link(&mut self, id: &str, role: DeviceRole) -> LinkCause {
        let link = LinkCause::default();
        self.links.push(DeviceLink {
            id: id.to_owned(),
            role,
            link: link.clone(),
        });
        link
    }

    /// The link of the device `id`, when it is a virtual device fitted here.
    #[must_use]
    pub fn link_of(&self, id: &str) -> Option<&LinkCause> {
        self.links.iter().find(|d| d.id == id).map(|d| &d.link)
    }

    /// Keeps the device `id` silent for `silent` from now, as a device slow to come
    /// up after power-on, then lets it answer; a cause put on its link meanwhile
    /// that is not silence stays. Returns `false` when `id` is no virtual device
    /// fitted here.
    ///
    /// # Errors
    /// The thread that lets the device answer again cannot start.
    pub(crate) fn silence_at_boot(&self, id: &str, silent: Duration) -> std::io::Result<bool> {
        let Some(link) = self.link_of(id).cloned() else {
            return Ok(false);
        };
        link.set(LinkState::Silent);
        std::thread::Builder::new()
            .name(format!("{id}-boot-silence"))
            .spawn(move || {
                std::thread::sleep(silent);
                if link.state() == LinkState::Silent {
                    link.set(LinkState::Up);
                }
            })?;
        Ok(true)
    }

    /// Holds the panel's reset button from `from` after now for `held` and lets it
    /// go, as a person at the robot would. Returns `false` when the robot has no
    /// virtual panel.
    ///
    /// # Errors
    /// The thread that holds the button cannot start.
    pub(crate) fn hold_reset_at_boot(
        &self,
        from: Duration,
        held: Duration,
    ) -> std::io::Result<bool> {
        let Some(button) = self.panel.clone() else {
            return Ok(false);
        };
        std::thread::Builder::new()
            .name("panel-reset-hold".into())
            .spawn(move || {
                std::thread::sleep(from);
                let Some(press) = button.press() else {
                    tracing::warn!(
                        "panel: another press held the button when the model's was due; not made"
                    );
                    return;
                };
                std::thread::sleep(held);
                drop(press);
            })?;
        Ok(true)
    }

    /// The handle the simulated world puts what it sees in the robot's safety
    /// fields by, when the model has a virtual scanner. See ADR-101.
    #[must_use]
    pub fn scanner_world(&self) -> Option<ScannerWorld> {
        self.scanner_world.clone()
    }

    /// Takes `link` as the robot's link to the fleet's broker: whoever relays that
    /// link cuts it while it reads disconnected, and holds a way back while that
    /// way reads silent.
    pub fn set_fleet_link(&mut self, link: FleetLink) {
        self.fleet_link = Some(link);
    }

    /// Takes `lost` as the way to have the robot lose its place; `None` where its
    /// localization is not simulated.
    #[must_use]
    pub(crate) fn with_place_lost(mut self, lost: Option<PlaceLost>) -> Self {
        self.place_lost = lost;
        self
    }

    /// Takes `handle` as the way to have the robot fail the fleet's flow cap.
    pub fn set_cap_fault(&mut self, handle: CapFaultHandle) {
        self.cap_fault = Some(handle);
    }

    /// The ids of the devices a link cause can name, in declaration order.
    pub fn devices(&self) -> impl Iterator<Item = &str> {
        self.links.iter().map(|d| d.id.as_str())
    }

    /// The cause names this robot takes: those whose device its model has.
    #[must_use]
    pub fn accepts(&self) -> Vec<&'static str> {
        CAUSE_NAMES
            .into_iter()
            .filter(|name| self.missing(name).is_none())
            .collect()
    }

    /// Why the cause `name` finds no device on this robot, `None` when it does.
    fn missing(&self, name: &str) -> Option<&'static str> {
        let has = match name {
            "estop_pressed" | "field_breach" => self.scanner.is_some(),
            "brake_stuck_released" => self.brake.is_some(),
            "contactor_welded" => self.contactor.is_some(),
            "bms_fault" | "soc_jump" | "charger_no_current" => self.bms.is_some(),
            "bms_silent" => self.links.iter().any(|d| d.role == DeviceRole::Bms),
            "device_silent" | "device_disconnected" => !self.links.is_empty(),
            "switch_position" => self.switch.is_some(),
            "place_lost" => self.place_lost.is_some(),
            "tilt" => self.tilt.is_some(),
            "fleet_link_lost" => self.fleet_link.is_some(),
            "speed_cap_unheeded" => self.cap_fault.is_some(),
            "scan_unreadable" | "scan_other_id" => self.reader.is_some(),
            _ => true,
        };
        (!has).then_some(match name {
            "estop_pressed" | "field_breach" => "protective-stop device",
            "brake_stuck_released" => "brake",
            "contactor_welded" => "contactor bank",
            "bms_fault" | "bms_silent" | "soc_jump" | "charger_no_current" => "BMS",
            "switch_position" => "operating switch",
            "place_lost" => "simulated localization",
            "tilt" => "IMU",
            "fleet_link_lost" => "relayed fleet link",
            "speed_cap_unheeded" => "fleet link",
            "scan_unreadable" | "scan_other_id" => "identifier reader",
            _ => "device",
        })
    }

    /// Checks `cause` finds its device here.
    fn check(&self, cause: &Cause) -> Result<(), CauseError> {
        if let Some(device) = self.missing(cause.name()) {
            return Err(CauseError::NoDevice(format!(
                "the robot's model has no {device} for `{}`",
                cause.name()
            )));
        }
        if let Cause::DeviceSilent(id) | Cause::DeviceDisconnected(id) = cause
            && !self.links.iter().any(|d| d.id == *id)
        {
            return Err(CauseError::NoDevice(format!(
                "the robot's model has no device `{id}`"
            )));
        }
        Ok(())
    }

    /// Puts `cause` on the devices (`on`) or takes it off. A link cause is left to
    /// [`Causes::relink`], which sees every cause standing on a link at once.
    fn set(&self, cause: &Cause, on: bool) {
        match cause {
            Cause::EstopPressed => {
                if let Some(scanner) = &self.scanner {
                    scanner.press_estop(on);
                }
            }
            Cause::FieldBreach(field) => {
                if let Some(scanner) = &self.scanner {
                    scanner.breach(*field, on);
                }
            }
            Cause::BrakeStuckReleased => {
                if let Some(brake) = &self.brake {
                    brake.stick_released(on);
                }
            }
            Cause::ContactorWelded => {
                if let Some(contactor) = &self.contactor {
                    contactor.weld_main(on);
                }
            }
            Cause::BmsFault(kind) => {
                if let Some(bms) = &self.bms {
                    bms.set(on.then_some(*kind));
                }
            }
            Cause::SocJump(by) => {
                if let Some(bms) = &self.bms {
                    // A share of the charge, (0, 1]: f32 holds it to the BMS's precision.
                    #[allow(clippy::cast_possible_truncation)]
                    bms.jump_soc(if on { *by as f32 } else { 0.0 });
                }
            }
            Cause::ChargerNoCurrent => {
                if let Some(bms) = &self.bms {
                    bms.stop_charge_current(on);
                }
            }
            Cause::SwitchPosition(position) => {
                if let Some((lever, built)) = &self.switch {
                    lever.turn(if on { *position } else { *built });
                }
            }
            Cause::PlaceLost => {
                if let Some(lost) = &self.place_lost {
                    lost.set(on);
                }
            }
            Cause::Tilt(roll_deg) => {
                if let Some(tilt) = &self.tilt {
                    tilt.set(if on { roll_deg.to_radians() } else { 0.0 });
                }
            }
            Cause::SpeedCapUnheeded(fault) => {
                if let Some(handle) = &self.cap_fault {
                    handle.set(on.then_some(*fault));
                }
            }
            Cause::ScanUnreadable(times) => {
                if let Some(reader) = &self.reader {
                    reader.miss(match (on, times) {
                        (false, _) => Misses::None,
                        (true, Some(times)) => Misses::Next(*times),
                        (true, None) => Misses::All,
                    });
                }
            }
            Cause::ScanOtherId(id) => {
                if let Some(reader) = &self.reader {
                    reader.read_as(on.then(|| id.clone()));
                }
            }
            Cause::BmsSilent
            | Cause::DeviceSilent(_)
            | Cause::DeviceDisconnected(_)
            | Cause::FleetLinkLost(_) => {}
        }
    }

    /// Whether the robot has come out of `cause` by itself, with nobody fixing it: a lost
    /// place, once a person says one near where the robot stands, and reads that find
    /// nothing, once as many as were asked for did.
    fn is_over(&self, cause: &Cause) -> bool {
        match cause {
            Cause::PlaceLost => self.place_lost.as_ref().is_some_and(|p| !p.get()),
            Cause::ScanUnreadable(_) => self
                .reader
                .as_ref()
                .is_some_and(|reader| reader.misses() == Misses::None),
            _ => false,
        }
    }

    /// Sets every link from the causes `standing`: a lost link over a silent one,
    /// and up where none names it.
    fn relink(&self, standing: &[Standing]) {
        for device in &self.links {
            let mut state = LinkState::Up;
            for cause in standing.iter().map(|s| &s.cause) {
                let named = match cause {
                    Cause::BmsSilent => device.role == DeviceRole::Bms,
                    Cause::DeviceSilent(id) | Cause::DeviceDisconnected(id) => *id == device.id,
                    _ => false,
                };
                if !named {
                    continue;
                }
                state = match (cause, state) {
                    (Cause::DeviceDisconnected(_), _) | (_, LinkState::Disconnected) => {
                        LinkState::Disconnected
                    }
                    _ => LinkState::Silent,
                };
            }
            device.link.set(state);
        }
        if let Some(link) = &self.fleet_link {
            let mut both = LinkState::Up;
            let mut down = LinkState::Up;
            for standing in standing {
                match standing.cause {
                    Cause::FleetLinkLost(LinkLoss::Cut) => both = LinkState::Disconnected,
                    Cause::FleetLinkLost(LinkLoss::Silent) if both == LinkState::Up => {
                        both = LinkState::Silent;
                    }
                    Cause::FleetLinkLost(LinkLoss::Deaf) => down = LinkState::Silent,
                    _ => {}
                }
            }
            link.both.set(both);
            link.down.set(down);
        }
    }
}

/// A cause standing on a robot, since `since_ms`.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub cause: Cause,
    /// The simulator's wall clock when it was put on, in milliseconds.
    pub since_ms: u64,
}

/// The causes standing on one robot, each until it is fixed, over the robot's
/// [`Causes`]. A cause stays until it is fixed or the robot comes out of it as a real one
/// would: nothing takes it off with time.
#[derive(Debug, Default)]
pub struct CauseBoard {
    causes: Causes,
    standing: Mutex<Vec<Standing>>,
}

impl CauseBoard {
    /// A board over `causes`, with nothing standing.
    #[must_use]
    pub fn new(causes: Causes) -> Self {
        Self {
            causes,
            standing: Mutex::new(Vec::new()),
        }
    }

    /// The robot's handles.
    #[must_use]
    pub fn causes(&self) -> &Causes {
        &self.causes
    }

    /// Puts `cause` on at `now_ms`. A cause of the same name already standing is
    /// replaced: taken off, and this one put on in its place.
    ///
    /// # Errors
    /// [`CauseError::NoDevice`] when the robot's model has no device it acts on;
    /// nothing changes then.
    pub fn put(&self, cause: Cause, now_ms: u64) -> Result<(), CauseError> {
        self.causes.check(&cause)?;
        let mut standing = self.lock();
        if let Some(i) = standing.iter().position(|s| s.cause.name() == cause.name()) {
            let old = standing.remove(i);
            self.causes.set(&old.cause, false);
        }
        self.causes.set(&cause, true);
        standing.push(Standing {
            cause,
            since_ms: now_ms,
        });
        self.causes.relink(&standing);
        Ok(())
    }

    /// Fixes the cause `name`: takes it off, the devices reporting normal again.
    /// Nothing happens when it does not stand.
    pub fn fix(&self, name: &str) {
        let mut standing = self.lock();
        if let Some(i) = standing.iter().position(|s| s.cause.name() == name) {
            let old = standing.remove(i);
            self.causes.set(&old.cause, false);
            self.causes.relink(&standing);
        }
    }

    /// The causes standing now, oldest first.
    #[must_use]
    pub fn standing(&self) -> Vec<Standing> {
        self.lock().clone()
    }

    /// A person moves the payload by hand to `to`, from the robot, the port it faces or
    /// between the two.
    ///
    /// # Errors
    /// [`CauseError::NoDevice`] when the robot's model has no transfer device that senses
    /// a payload; [`CauseError::Busy`] when it faces no port to put one on.
    pub fn move_payload(&self, to: MovedTo) -> Result<(), CauseError> {
        let equipment = self.causes.equipment.as_ref().ok_or_else(|| {
            CauseError::NoDevice("the robot's model has no device that senses a payload".into())
        })?;
        equipment.move_payload(to).map_err(CauseError::Busy)
    }

    /// A person's reset: holds the panel's reset button down for [`RESET_PRESS`]
    /// and lets it go.
    ///
    /// # Errors
    /// [`CauseError::NoDevice`] when the robot's model has no system panel.
    pub async fn reset(&self) -> Result<(), CauseError> {
        self.reset_held(RESET_PRESS).await
    }

    /// A person holding the panel's reset button down for `held` and letting it go:
    /// held past the panel's long press, the release asks for a system reset. Given
    /// up before its time, the press lets the button go then.
    ///
    /// Returns once the panel has read the button let go, so a press made next is
    /// one of its own, not this one held on; a panel not read within
    /// [`RELEASE_READ_WITHIN`] leaves the next press busy.
    ///
    /// # Errors
    /// [`CauseError::NoDevice`] when the robot's model has no system panel;
    /// [`CauseError::Busy`] while another press holds the button or the panel has yet
    /// to read the last one let go.
    pub async fn reset_held(&self, held: Duration) -> Result<(), CauseError> {
        let button = self.causes.panel.as_ref().ok_or_else(|| {
            CauseError::NoDevice("the robot's model has no system panel to reset at".into())
        })?;
        let press = button.press().ok_or_else(|| {
            CauseError::Busy(
                "another press holds the panel's reset button, or the panel has yet to read \
                 the last one let go"
                    .into(),
            )
        })?;
        tokio::time::sleep(held).await;
        drop(press);
        let deadline = tokio::time::Instant::now() + RELEASE_READ_WITHIN;
        while button.release_unread() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok(())
    }

    /// The causes standing, without those the robot came out of by itself.
    fn lock(&self) -> MutexGuard<'_, Vec<Standing>> {
        let mut standing = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
        standing.retain(|s| !self.causes.is_over(&s.cause));
        standing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(name: &str, params: &Value) -> Result<Cause, CauseError> {
        Cause::parse(name, params)
    }

    #[test]
    fn every_name_parses_and_says_its_parameters_back() {
        let samples = [
            ("estop_pressed", json!({})),
            ("field_breach", json!({ "field": "protective" })),
            ("brake_stuck_released", json!(null)),
            ("contactor_welded", json!({})),
            ("bms_fault", json!({ "kind": "sensor_fault" })),
            ("bms_silent", json!({})),
            ("device_silent", json!({ "device": "bms" })),
            ("device_disconnected", json!({ "device": "scanner" })),
            ("switch_position", json!({ "position": "manual" })),
            ("place_lost", json!({})),
            ("tilt", json!({ "roll_deg": 4.5 })),
            ("fleet_link_lost", json!({})),
            ("soc_jump", json!({ "by": 0.15 })),
            ("charger_no_current", json!({})),
            ("speed_cap_unheeded", json!({ "mode": "silent" })),
            ("scan_unreadable", json!({ "times": 2 })),
            ("scan_other_id", json!({ "id": "C-9" })),
        ];
        assert_eq!(samples.len(), CAUSE_NAMES.len());
        for (name, params) in samples {
            let cause = parse(name, &params).unwrap();
            assert_eq!(cause.name(), name);
            assert_eq!(Cause::parse(name, &cause.params()).unwrap(), cause);
        }
    }

    #[test]
    fn a_lost_fleet_link_is_cut_unless_it_is_asked_silent() {
        let lost = |params| parse("fleet_link_lost", &params);
        assert_eq!(
            lost(json!({})).unwrap(),
            Cause::FleetLinkLost(LinkLoss::Cut)
        );
        let silent = lost(json!({ "mode": "silent" })).unwrap();
        assert_eq!(silent, Cause::FleetLinkLost(LinkLoss::Silent));
        assert_eq!(
            Cause::parse("fleet_link_lost", &silent.params()).unwrap(),
            silent
        );
        let deaf = lost(json!({ "mode": "deaf" })).unwrap();
        assert_eq!(deaf, Cause::FleetLinkLost(LinkLoss::Deaf));
        assert_eq!(
            Cause::parse("fleet_link_lost", &deaf.params()).unwrap(),
            deaf
        );
        assert!(matches!(
            lost(json!({ "mode": "slow" })),
            Err(CauseError::Params(_))
        ));
    }

    #[test]
    fn unknown_names_keys_and_values_are_refused() {
        assert!(matches!(
            parse("warp_core_breach", &json!({})),
            Err(CauseError::Unknown(_))
        ));
        assert!(matches!(
            parse("estop_pressed", &json!({ "hard": true })),
            Err(CauseError::Params(_))
        ));
        assert!(matches!(
            parse("field_breach", &json!({ "field": "hardware" })),
            Err(CauseError::Params(_))
        ));
        assert!(matches!(
            parse("field_breach", &json!({})),
            Err(CauseError::Params(_))
        ));
        assert!(matches!(
            parse("tilt", &json!({ "roll_deg": 120.0 })),
            Err(CauseError::Params(_))
        ));
        assert!(matches!(
            parse("tilt", &json!([])),
            Err(CauseError::Params(_))
        ));
        for by in [json!(0.0), json!(1.5), json!("0.1")] {
            assert!(
                matches!(
                    parse("soc_jump", &json!({ "by": by })),
                    Err(CauseError::Params(_))
                ),
                "{by}"
            );
        }
        assert!(matches!(
            parse("soc_jump", &json!({})),
            Err(CauseError::Params(_))
        ));
    }

    /// Reads that find nothing are over once as many as asked for did; without a number
    /// they go on until fixed.
    #[test]
    fn a_reader_reads_again_once_its_misses_are_spent_or_fixed() {
        let reader = ReaderCause::default();
        let board = CauseBoard::new(Causes {
            reader: Some(reader.clone()),
            ..Causes::default()
        });
        assert_eq!(
            board.causes().accepts(),
            ["scan_unreadable", "scan_other_id"]
        );
        board.put(Cause::ScanUnreadable(Some(2)), 0).unwrap();
        assert_eq!(reader.misses(), Misses::Next(2));
        assert_eq!(board.standing().len(), 1);
        reader.miss(Misses::None);
        assert!(board.standing().is_empty(), "spent");

        board.put(Cause::ScanUnreadable(None), 0).unwrap();
        assert_eq!(reader.misses(), Misses::All);
        board.fix("scan_unreadable");
        assert_eq!(reader.misses(), Misses::None);
        for params in [json!({ "times": 0 }), json!({ "times": "2" })] {
            assert!(matches!(
                parse("scan_unreadable", &params),
                Err(CauseError::Params(_))
            ));
        }
        assert!(matches!(
            parse("scan_other_id", &json!({ "id": "" })),
            Err(CauseError::Params(_))
        ));
    }

    fn fitted() -> Causes {
        let mut causes = Causes {
            scanner: Some(ScannerCause::default()),
            ..Causes::default()
        };
        causes.link("bms", DeviceRole::Bms);
        causes.link("scanner", DeviceRole::ProtectiveStop);
        causes
    }

    #[test]
    fn a_robot_takes_only_the_causes_its_devices_can_carry() {
        let board = CauseBoard::new(fitted());
        assert_eq!(
            board.causes().accepts(),
            [
                "estop_pressed",
                "field_breach",
                "bms_silent",
                "device_silent",
                "device_disconnected"
            ]
        );
        assert!(matches!(
            board.put(Cause::BrakeStuckReleased, 0),
            Err(CauseError::NoDevice(_))
        ));
        assert!(matches!(
            board.put(Cause::DeviceSilent("imu".into()), 0),
            Err(CauseError::NoDevice(_))
        ));
        assert!(board.standing().is_empty(), "nothing changed");
        assert!(
            matches!(
                board.put(Cause::FleetLinkLost(LinkLoss::Cut), 0),
                Err(CauseError::NoDevice(_))
            ),
            "no relayed fleet link"
        );
    }

    #[test]
    fn a_relayed_fleet_link_is_cut_while_the_cause_stands() {
        let mut causes = fitted();
        let link = FleetLink::default();
        causes.set_fleet_link(link.clone());
        let board = CauseBoard::new(causes);
        assert!(board.causes().accepts().contains(&"fleet_link_lost"));
        board.put(Cause::FleetLinkLost(LinkLoss::Cut), 0).unwrap();
        assert_eq!(link.both.state(), LinkState::Disconnected);
        board.put(Cause::DeviceSilent("bms".into()), 1).unwrap();
        assert_eq!(
            link.both.state(),
            LinkState::Disconnected,
            "other causes leave it cut"
        );
        board.fix("fleet_link_lost");
        assert_eq!(link.both.state(), LinkState::Up);
    }

    /// An unheeded cap is echoed unless asked silent; it goes on the robot's fleet
    /// link while it stands, and only on a robot whose fleet link it reaches.
    #[test]
    fn an_unheeded_speed_cap_goes_on_the_fleet_link_while_it_stands() {
        let unheeded = |params| parse("speed_cap_unheeded", &params);
        assert_eq!(
            unheeded(json!({})).unwrap(),
            Cause::SpeedCapUnheeded(CapFault::Echoed)
        );
        assert!(matches!(
            unheeded(json!({ "mode": "slow" })),
            Err(CauseError::Params(_))
        ));
        let plain = CauseBoard::new(fitted());
        assert!(!plain.causes().accepts().contains(&"speed_cap_unheeded"));
        assert!(matches!(
            plain.put(Cause::SpeedCapUnheeded(CapFault::Echoed), 0),
            Err(CauseError::NoDevice(_))
        ));

        let mut causes = fitted();
        let handle = CapFaultHandle::default();
        causes.set_cap_fault(handle.clone());
        let board = CauseBoard::new(causes);
        assert!(board.causes().accepts().contains(&"speed_cap_unheeded"));
        board
            .put(Cause::SpeedCapUnheeded(CapFault::Echoed), 0)
            .unwrap();
        assert_eq!(handle.get(), Some(CapFault::Echoed));
        board
            .put(Cause::SpeedCapUnheeded(CapFault::Silent), 1)
            .unwrap();
        assert_eq!(handle.get(), Some(CapFault::Silent), "replaced");
        board.fix("speed_cap_unheeded");
        assert_eq!(handle.get(), None);
    }

    #[test]
    fn a_deaf_fleet_link_holds_only_the_way_down_to_the_robot() {
        let mut causes = fitted();
        let link = FleetLink::default();
        causes.set_fleet_link(link.clone());
        let board = CauseBoard::new(causes);
        board.put(Cause::FleetLinkLost(LinkLoss::Deaf), 0).unwrap();
        assert_eq!(
            (link.both.state(), link.down.state()),
            (LinkState::Up, LinkState::Silent)
        );
        board
            .put(Cause::FleetLinkLost(LinkLoss::Silent), 1)
            .unwrap();
        assert_eq!(
            (link.both.state(), link.down.state()),
            (LinkState::Silent, LinkState::Up),
            "putting the cause again replaces the deaf way"
        );
        board.fix("fleet_link_lost");
        assert_eq!(
            (link.both.state(), link.down.state()),
            (LinkState::Up, LinkState::Up)
        );
    }

    /// The two battery causes reach the BMS frame through the board's handle, and
    /// fixing them reads the pack again.
    #[test]
    fn a_soc_jump_and_a_charger_with_no_current_reach_the_bms_frame() {
        use probe_device::bms::BmsPort;
        use probe_device::{Connectable, DeviceDriver};
        use probe_device_bms_virtual::VirtualBattery;

        let mut causes = fitted();
        let bms = causes.bms.get_or_insert_default().clone();
        let board = CauseBoard::new(causes);
        assert!(board.causes().accepts().contains(&"soc_jump"));
        assert!(board.causes().accepts().contains(&"charger_no_current"));
        let mut battery = VirtualBattery::new("bms", 0.5, 0.01).with_cause(bms);
        battery.connect(Duration::from_millis(1)).unwrap();
        battery.set_charging(true);
        let mut read = || {
            battery.read().unwrap();
            let frame = battery.latest_telemetry().unwrap();
            (battery.soc(), frame.soc_reported, frame.pack_current_a)
        };

        board.put(Cause::SocJump(0.2), 0).unwrap();
        let (pack, reading, current) = read();
        assert!((reading - pack - 0.2).abs() < 1e-6, "{reading} over {pack}");
        assert!(current < 0.0, "the charger's current flows");

        board.put(Cause::ChargerNoCurrent, 1).unwrap();
        let (before, _, _) = read();
        let (after, _, current) = read();
        assert!((after - before).abs() < 1e-6, "the pack gains nothing");
        assert!(current.abs() < 1e-6, "{current} A");

        board.fix("soc_jump");
        board.fix("charger_no_current");
        let (pack, reading, current) = read();
        assert!((reading - pack).abs() < 1e-6);
        assert!(current < 0.0);
    }

    #[test]
    fn putting_a_cause_again_replaces_it_and_fixing_takes_it_off() {
        let board = CauseBoard::new(fitted());
        let link = |id: &str| {
            board
                .causes()
                .links
                .iter()
                .find(|d| d.id == id)
                .unwrap()
                .link
                .state()
        };
        board.put(Cause::DeviceSilent("bms".into()), 1).unwrap();
        assert_eq!(link("bms"), LinkState::Silent);
        board.put(Cause::DeviceSilent("scanner".into()), 2).unwrap();
        assert_eq!(link("bms"), LinkState::Up, "replaced");
        assert_eq!(link("scanner"), LinkState::Silent);
        assert_eq!(board.standing().len(), 1);
        assert_eq!(board.standing()[0].since_ms, 2);

        board.put(Cause::BmsSilent, 3).unwrap();
        board
            .put(Cause::DeviceDisconnected("bms".into()), 4)
            .unwrap();
        assert_eq!(link("bms"), LinkState::Disconnected, "a lost link wins");
        board.fix("device_disconnected");
        assert_eq!(link("bms"), LinkState::Silent, "the BMS is still silent");
        board.fix("bms_silent");
        board.fix("device_silent");
        board.fix("device_silent");
        assert_eq!(link("bms"), LinkState::Up);
        assert_eq!(link("scanner"), LinkState::Up);
        assert!(board.standing().is_empty());
    }
}

/// Each cause on an assembled robot: put on, the alarm the catalog gives it; fixed,
/// what clears by its source clears; reset, what latched clears.
#[cfg(test)]
mod on_a_robot {
    use std::time::Duration;

    use probe_robot::alarm::{AlarmCode, codes};
    use probe_robot::runtime::RuntimeEvent;
    use probe_runtime::RobotProcess;
    use probe_runtime::config::ModelConfig;

    use super::*;

    /// A robot with every virtual device the causes act on, nothing tested at start.
    const MODEL: &str = r#"
[robot]
name = "every-device"

[self_test]
brake = "none"
brake_release_test = false
main_contactor = "none"
localization_motion = "none"

[[devices]]
id = "bms"
type = "virtual_battery"

[[devices]]
id = "mc"
type = "virtual_contactor"

[[devices]]
id = "scan"
type = "virtual_safety_scanner"

[[devices]]
id = "switch"
type = "virtual_operating_switch"

[[devices]]
id = "brake"
type = "virtual_brake"

[[devices]]
id = "panel"
type = "virtual_system_panel"

[[devices]]
id = "imu"
type = "virtual_imu"

[[devices]]
id = "lamp"
type = "virtual_indicator"
"#;

    fn robot() -> (RobotProcess, CauseBoard) {
        robot_of(MODEL)
    }

    /// A robot of `model`, testing its main contactor at start as `assemble` does.
    fn robot_of(model: &str) -> (RobotProcess, CauseBoard) {
        use probe_runtime::config::MainContactorTest;

        let config = ModelConfig::from_toml_str(model).unwrap();
        let (mut process, _) =
            crate::assembly::spawn_robot(&config, uuid::Uuid::new_v4(), false).unwrap();
        let fitted = crate::assembly::attach_devices(&mut process, &config).unwrap();
        if config.self_test.main_contactor == MainContactorTest::OpenRequest {
            process.test_main_contactor_at_start().unwrap();
        }
        (process, CauseBoard::new(fitted.causes))
    }

    fn raised(process: &RobotProcess, code: AlarmCode) -> bool {
        process.async_handle.alarms_rx.borrow().contains(code)
    }

    /// [`MODEL`] with the panel's long press at one second and its panel section
    /// carrying `panel_keys`.
    fn panel_model(panel_keys: &str) -> String {
        MODEL.replace(
            "type = \"virtual_system_panel\"\n",
            &format!("type = \"virtual_system_panel\"\n{panel_keys}"),
        ) + "\n[system_panel]\nlong_press_s = 1\n"
    }

    /// `model` declared simulated: the drill keys of its devices take effect only so.
    fn simulated(model: &str) -> String {
        format!("{model}\n[simulation]\nlevel = \"localization\"\n")
    }

    /// The next system reset the robot is asked for, taken or refused, within ten
    /// seconds; `None` when none comes.
    async fn system_reset_asked(
        events: &mut tokio::sync::broadcast::Receiver<RuntimeEvent>,
    ) -> Option<RuntimeEvent> {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match events.recv().await {
                    Ok(
                        event @ (RuntimeEvent::SystemResetRequested
                        | RuntimeEvent::SystemResetRefused { .. }),
                    ) => return Some(event),
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                }
            }
        })
        .await
        .ok()
        .flatten()
    }

    /// A reset held past the panel's long press asks for a system reset as it is let
    /// go, which this robot refuses, as no agent would start it again; a short one
    /// asks for none.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_held_past_the_long_press_asks_for_a_system_reset() {
        let (process, board) = robot_of(&panel_model(""));
        settled(&process).await;
        let mut events = process.async_handle.subscribe_events();
        board.reset().await.unwrap();
        board
            .reset_held(Duration::from_millis(1_500))
            .await
            .unwrap();
        let asked = system_reset_asked(&mut events).await;
        assert!(
            matches!(asked, Some(RuntimeEvent::SystemResetRefused { .. })),
            "{asked:?}"
        );
        assert!(
            system_reset_asked(&mut events).await.is_none(),
            "the short press asked for none"
        );
    }

    /// Two short presses one after the other are two short presses: the second is
    /// not made before the panel has read the first let go, so the two are never read
    /// as one held past the long press.
    #[tokio::test(flavor = "multi_thread")]
    async fn two_short_presses_one_after_the_other_ask_for_no_system_reset() {
        let (process, board) = robot_of(&panel_model(""));
        settled(&process).await;
        let mut events = process.async_handle.subscribe_events();
        board.reset_held(Duration::from_millis(700)).await.unwrap();
        board.reset_held(Duration::from_millis(700)).await.unwrap();
        assert!(
            system_reset_asked(&mut events).await.is_none(),
            "neither press was a long one"
        );
    }

    /// A press while another holds the panel's button is refused and takes nothing
    /// from it: the long press still asks for its system reset as it is let go.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_press_while_another_holds_the_button_is_refused() {
        let (process, board) = robot_of(&panel_model(""));
        settled(&process).await;
        let board = std::sync::Arc::new(board);
        let mut events = process.async_handle.subscribe_events();
        let holding = std::sync::Arc::clone(&board);
        let long = tokio::spawn(async move { holding.reset_held(Duration::from_secs(3)).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            matches!(board.reset().await, Err(CauseError::Busy(_))),
            "the short press finds the button held"
        );
        long.await.unwrap().unwrap();
        let asked = system_reset_asked(&mut events).await;
        assert!(
            matches!(asked, Some(RuntimeEvent::SystemResetRefused { .. })),
            "{asked:?}"
        );
    }

    /// A press given up before its time lets the button go: the next press is timed
    /// from its own start, not the given-up one's.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_press_given_up_lets_the_button_go() {
        let (process, board) = robot_of(&panel_model(""));
        settled(&process).await;
        let mut events = process.async_handle.subscribe_events();
        let given_up = tokio::time::timeout(
            Duration::from_millis(500),
            board.reset_held(Duration::from_secs(3)),
        )
        .await;
        assert!(given_up.is_err(), "given up while held");
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        board.reset().await.unwrap();
        assert!(
            system_reset_asked(&mut events).await.is_none(),
            "neither press was a long one"
        );
    }

    /// A model can hold the panel's reset button from some seconds after start for
    /// some seconds, as a person would at the robot: let go past the long press, it
    /// asks for a system reset with nobody pressing from outside.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_the_model_holds_at_boot_asks_for_a_system_reset_on_its_release() {
        let (process, _board) = robot_of(&simulated(&panel_model(
            "reset_held_from_s = 1\nreset_held_for_s = 2\n",
        )));
        let mut events = process.async_handle.subscribe_events();
        let asked = system_reset_asked(&mut events).await;
        assert!(
            matches!(asked, Some(RuntimeEvent::SystemResetRefused { .. })),
            "{asked:?}"
        );
    }

    /// The hold at boot is a drill's: a model not declared simulated refuses it, as
    /// one driving a robot of its own whose panel nobody drills; its panel without
    /// the keys is fitted as ever.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_held_at_boot_is_a_simulated_model_s_only() {
        let fit = |model: String| {
            let config = ModelConfig::from_toml_str(&model).unwrap();
            let (mut process, _) =
                crate::assembly::spawn_robot(&config, uuid::Uuid::new_v4(), false).unwrap();
            crate::assembly::attach_devices(&mut process, &config).map(|_| ())
        };
        let keys = "reset_held_from_s = 1\nreset_held_for_s = 2\n";
        assert!(matches!(
            fit(panel_model(keys)),
            Err(crate::factory::FactoryError::InvalidParam {
                key: "reset_held_from_s",
                ..
            })
        ));
        assert!(fit(simulated(&panel_model(keys))).is_ok());
        assert!(fit(panel_model("")).is_ok());
    }

    /// The hold at boot is a virtual panel's, both keys together, from 0 to 600 s
    /// after start and held 1 to 60 s.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_held_at_boot_needs_both_keys_in_range() {
        for keys in [
            "reset_held_from_s = 1\n",
            "reset_held_for_s = 2\n",
            "reset_held_from_s = 601\nreset_held_for_s = 2\n",
            "reset_held_from_s = 1\nreset_held_for_s = 0\n",
            "reset_held_from_s = 1\nreset_held_for_s = 61\n",
        ] {
            let config = ModelConfig::from_toml_str(&simulated(&panel_model(keys))).unwrap();
            let (mut process, _) =
                crate::assembly::spawn_robot(&config, uuid::Uuid::new_v4(), false).unwrap();
            assert!(
                crate::assembly::attach_devices(&mut process, &config).is_err(),
                "{keys}"
            );
        }
    }

    /// Waits up to `seconds` for `holds`.
    async fn within(seconds: u64, mut holds: impl FnMut() -> bool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
        while tokio::time::Instant::now() < deadline {
            if holds() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        holds()
    }

    /// Waits until every device has answered once: before that, a device's silence
    /// counts against its first-answer time, not against the watch on a device that
    /// fell silent.
    async fn settled(process: &RobotProcess) {
        use probe_robot::self_check::{CheckItem, StepState};

        let answered = || {
            process
                .async_handle
                .self_check_rx
                .borrow()
                .step(CheckItem::DevicesAnswer)
                .is_some_and(|step| step.state == StepState::Passed)
        };
        assert!(within(10, answered).await, "every device answers");
        assert!(
            !raised(process, codes::STOP_LATCHED),
            "the robot starts clear"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pressed_estop_latches_and_waits_for_the_reset_after_it_is_fixed() {
        let (process, board) = robot();
        settled(&process).await;
        board.put(Cause::EstopPressed, 0).unwrap();
        assert!(within(5, || raised(&process, codes::INTERLOCK_ESTOP_INPUT)).await);
        assert!(within(5, || raised(&process, codes::STOP_LATCHED)).await);

        board.fix("estop_pressed");
        assert!(within(5, || !raised(&process, codes::INTERLOCK_ESTOP_INPUT)).await);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(raised(&process, codes::STOP_LATCHED), "fixed is not reset");

        board.reset().await.unwrap();
        assert!(within(5, || !raised(&process, codes::STOP_LATCHED)).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reset_with_the_estop_still_pressed_latches_again() {
        let (process, board) = robot();
        settled(&process).await;
        board.put(Cause::EstopPressed, 0).unwrap();
        assert!(within(5, || raised(&process, codes::STOP_LATCHED)).await);
        board.reset().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            raised(&process, codes::STOP_LATCHED),
            "its source raises it again"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_breached_field_stops_or_slows_the_robot_until_it_is_fixed() {
        let (process, board) = robot();
        settled(&process).await;
        board.put(Cause::FieldBreach(Field::Protective), 0).unwrap();
        assert!(within(5, || raised(&process, codes::SAFETY_FIELD_SW_PROTECTIVE)).await);
        board.put(Cause::FieldBreach(Field::Warning), 1).unwrap();
        assert!(within(5, || raised(&process, codes::SAFETY_FIELD_WARNING_1)).await);
        assert!(within(5, || !raised(&process, codes::SAFETY_FIELD_SW_PROTECTIVE)).await);
        board.fix("field_breach");
        assert!(within(5, || !raised(&process, codes::SAFETY_FIELD_WARNING_1)).await);
        assert!(!raised(&process, codes::STOP_LATCHED), "neither latches");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bms_fault_is_an_emergency_stop_that_clears_with_a_reset_once_fixed() {
        for (kind, code) in [
            (
                BmsFault::OverTemperature,
                codes::BMS_CELL_OVERTEMP_DISCHARGE,
            ),
            (BmsFault::CellVoltage, codes::BMS_CELL_UNDERVOLTAGE),
            (BmsFault::SensorFault, codes::BMS_SENSOR_FAULT),
        ] {
            let (process, board) = robot();
            settled(&process).await;
            board.put(Cause::BmsFault(kind), 0).unwrap();
            assert!(within(5, || raised(&process, code)).await, "{code:?}");
            assert!(within(5, || raised(&process, codes::STOP_LATCHED)).await);
            board.fix("bms_fault");
            assert!(within(5, || !raised(&process, code)).await, "{code:?}");
            board.reset().await.unwrap();
            assert!(within(5, || !raised(&process, codes::STOP_LATCHED)).await);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_silent_bms_raises_its_communication_loss_until_it_answers() {
        let (process, board) = robot();
        settled(&process).await;
        board.put(Cause::BmsSilent, 0).unwrap();
        assert!(within(5, || raised(&process, codes::BMS_COMMUNICATION_LOST)).await);
        board.fix("bms_silent");
        assert!(within(10, || !raised(&process, codes::BMS_COMMUNICATION_LOST)).await);
    }

    /// Every device's silence raises its own code, and every one clears once the
    /// device answers again.
    #[tokio::test(flavor = "multi_thread")]
    async fn each_silent_device_raises_its_own_code_until_it_answers() {
        let (process, board) = robot();
        settled(&process).await;
        let silences = [
            ("bms", codes::BMS_COMMUNICATION_LOST),
            ("mc", codes::CONTACTOR_CONTROLLER_COMM_LOSS),
            ("scan", codes::SAFETY_SCANNER_COMM_LOSS),
            ("switch", codes::OPERATING_SWITCH_COMM_LOSS),
            ("brake", codes::BRAKE_CONTROLLER_COMM_LOSS),
            ("panel", codes::SYSTEM_PANEL_COMM_LOSS),
            ("imu", codes::IMU_COMM_LOSS),
            ("lamp", codes::INDICATOR_COMM_LOSS),
        ];
        assert_eq!(
            board.causes().devices().collect::<Vec<_>>(),
            silences.map(|(id, _)| id)
        );
        for device in &board.causes().links {
            device.link.set(LinkState::Silent);
        }
        for (id, code) in silences {
            assert!(within(5, || raised(&process, code)).await, "{id}: {code:?}");
        }
        for device in &board.causes().links {
            device.link.set(LinkState::Up);
        }
        for (id, code) in silences {
            assert!(
                within(10, || !raised(&process, code)).await,
                "{id}: {code:?}"
            );
        }
    }

    /// A device whose link stays down past its retries goes into error, and still
    /// comes back once the link is fixed: its alarm clears by its source.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_lost_past_its_retries_comes_back_once_fixed() {
        let (mut process, board) = robot();
        settled(&process).await;
        board
            .put(Cause::DeviceDisconnected("imu".into()), 0)
            .unwrap();
        assert!(within(5, || raised(&process, codes::IMU_COMM_LOSS)).await);
        // Five failed connects a second apart, one reset, five more: in error.
        let in_error = || {
            use probe_runtime::device_task::DeviceState;
            process
                .device_manager()
                .device_states()
                .into_iter()
                .any(|(id, state)| id == "imu" && state == DeviceState::Error)
        };
        assert!(within(15, in_error).await, "past its retries");
        board.fix("device_disconnected");
        assert!(within(15, || !raised(&process, codes::IMU_COMM_LOSS)).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_switch_sets_the_mode_and_fixing_turns_it_back() {
        use probe_robot::RobotModeState;

        let (process, board) = robot();
        settled(&process).await;
        let mode = || process.async_handle.duty_rx.borrow().mode;
        assert!(within(5, || mode() == RobotModeState::Automatic).await);
        board
            .put(Cause::SwitchPosition(SwitchPosition::Manual), 0)
            .unwrap();
        assert!(within(5, || mode() == RobotModeState::Manual).await);
        board.fix("switch_position");
        assert!(within(5, || mode() == RobotModeState::Automatic).await);
    }
    /// Brakes that do not engage are Critical: fixing them clears the code, and the
    /// fault it latched waits for a restart.
    #[tokio::test(flavor = "multi_thread")]
    async fn stuck_brakes_latch_a_fault_that_outlasts_the_fix() {
        let (process, board) = robot();
        settled(&process).await;
        board.put(Cause::BrakeStuckReleased, 0).unwrap();
        assert!(within(5, || raised(&process, codes::BRAKE_ENGAGE_TIMEOUT)).await);
        assert!(within(5, || raised(&process, codes::CRITICAL_FAULT)).await);
        board.fix("brake_stuck_released");
        assert!(within(5, || !raised(&process, codes::BRAKE_ENGAGE_TIMEOUT)).await);
        board.reset().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            raised(&process, codes::CRITICAL_FAULT),
            "only a restart clears it"
        );
    }

    /// A welded main contactor stays closed through the cut a full stop asks for,
    /// and drops out once the weld is fixed.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_welded_main_contactor_holds_through_the_cut_until_it_is_fixed() {
        let (process, board) = robot();
        settled(&process).await;
        board.put(Cause::ContactorWelded, 0).unwrap();
        process
            .send_command(probe_runtime::ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(within(5, || raised(&process, codes::STOP_LATCHED)).await);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(
            !raised(&process, codes::CONTACTOR_MAIN_OPEN),
            "welded closed"
        );
        board.fix("contactor_welded");
        assert!(within(5, || raised(&process, codes::CONTACTOR_MAIN_OPEN)).await);
        assert!(
            !raised(&process, codes::CONTACTOR_WELD_DETECTED),
            "this model's PLC takes no cut request: nothing to find"
        );
    }

    /// On a model whose PLC takes the cut request, the cut a full stop asks for finds
    /// the weld: a fault that outlasts the fix.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_cut_finds_a_welded_main_contactor_where_the_plc_takes_the_request() {
        let model = MODEL.replace(
            "main_contactor = \"none\"",
            "main_contactor = \"open_request\"\nmain_contactor_reclose = \"plc_auto\"",
        );
        assert_ne!(model, MODEL, "the fixture changed the test");
        let (process, board) = robot_of(&model);
        settled(&process).await;
        let started = || {
            use probe_robot::self_check::{CheckItem, StepState};
            process
                .async_handle
                .self_check_rx
                .borrow()
                .step(CheckItem::MainContactorOpen)
                .is_some_and(|step| step.state == StepState::Passed)
        };
        assert!(within(10, started).await, "start-up saw it open");
        assert!(within(5, || !raised(&process, codes::CONTACTOR_MAIN_OPEN)).await);

        board.put(Cause::ContactorWelded, 0).unwrap();
        process
            .send_command(probe_runtime::ControlCommand::EmergencyStop)
            .await
            .unwrap();
        assert!(within(5, || raised(&process, codes::CONTACTOR_WELD_DETECTED)).await);
        assert!(within(5, || raised(&process, codes::CRITICAL_FAULT)).await);
        board.fix("contactor_welded");
        board.reset().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            raised(&process, codes::CONTACTOR_WELD_DETECTED),
            "until restarted"
        );
    }
}
