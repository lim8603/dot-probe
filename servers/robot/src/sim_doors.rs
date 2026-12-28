//! The doors simulated robots pass through on their routes: one world of doors for
//! the process, found by the door's placement id, so every robot the process runs
//! shares a door for real and passes it one at a time.
//!
//! A door is built the first time a robot's task names it ([`DoorPass`]), from that
//! pass's protocol and radio address, and lasts as long as the process. Both ports
//! of a door share its radio address, so a door is one port here, whichever side
//! the robot comes from; an infrared door is the port the robot faces.
//!
//! The simulation makes a door misbehave through [`DoorFault`]s, put on and fixed
//! by the door's id. A fault put on a door no robot has met yet is kept and takes
//! hold once the door is built. A door stands at most one misbehaviour at a time,
//! and a slow leaf besides. See ADR-102.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use probe_device_pio_virtual::world::{EquipmentWorld, Facing, PortSpec, WorldPio};
use probe_fleet_interface::equipment::DoorPass;
use probe_handshake::DoorCause;
use probe_handshake::sim::{DOOR_CLOSE_MS, DOOR_OPEN_MS};
use serde_json::{Map, Value, json};

/// Every fault a door takes, by name.
pub const DOOR_FAULT_NAMES: [&str; 6] = [
    "stuck_closed",
    "stuck_open",
    "closes_on_pass",
    "error",
    "silent",
    "slow",
];

/// The longest a slow leaf may take to open or to close, in ms.
const SLOWEST_MS: u64 = 600_000;

/// What the simulation does to a door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorFault {
    /// The door misbehaves as the cause says.
    Misbehaves(DoorCause),
    /// Its leaf opens in `open_ms` and closes in `close_ms`.
    Slow { open_ms: u64, close_ms: u64 },
}

/// Why a fault could not be put on a door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoorFaultError {
    /// No such fault name.
    Unknown(String),
    /// Its parameters are missing, unknown or out of range.
    Params(String),
    /// Another misbehaviour stands on the door: it is fixed first, so a door never
    /// changes what it does wrong without a word.
    Standing { door: String, fault: &'static str },
}

impl std::fmt::Display for DoorFaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(name) => write!(f, "no door fault `{name}`"),
            Self::Params(why) => f.write_str(why),
            Self::Standing { door, fault } => {
                write!(f, "door {door:?} stands `{fault}`; fix it first")
            }
        }
    }
}

impl std::error::Error for DoorFaultError {}

impl DoorFault {
    /// The fault `name` with `params`, a JSON object or `null`.
    ///
    /// # Errors
    /// [`DoorFaultError::Unknown`] for a name not in [`DOOR_FAULT_NAMES`], and
    /// [`DoorFaultError::Params`] for parameters it does not take or cannot read.
    pub fn parse(name: &str, params: &Value) -> Result<Self, DoorFaultError> {
        let empty = Map::new();
        let params = match params {
            Value::Null => &empty,
            Value::Object(map) => map,
            _ => {
                return Err(DoorFaultError::Params(
                    "parameters are a JSON object".into(),
                ));
            }
        };
        let fault = match name {
            "stuck_closed" => Self::Misbehaves(DoorCause::StuckClosed),
            "stuck_open" => Self::Misbehaves(DoorCause::StuckOpen),
            "closes_on_pass" => Self::Misbehaves(DoorCause::ClosesOnPass),
            "error" => Self::Misbehaves(DoorCause::Error),
            "silent" => Self::Misbehaves(DoorCause::Silent),
            "slow" => Self::Slow {
                open_ms: millis(params, "open_ms")?,
                close_ms: millis(params, "close_ms")?,
            },
            other => return Err(DoorFaultError::Unknown(other.to_owned())),
        };
        let known: &[&str] = match fault {
            Self::Misbehaves(_) => &[],
            Self::Slow { .. } => &["open_ms", "close_ms"],
        };
        if let Some(key) = params.keys().find(|key| !known.contains(&key.as_str())) {
            return Err(DoorFaultError::Params(format!("`{name}` takes no `{key}`")));
        }
        Ok(fault)
    }

    /// Its name, as [`DOOR_FAULT_NAMES`] lists it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Misbehaves(DoorCause::StuckClosed) => "stuck_closed",
            Self::Misbehaves(DoorCause::StuckOpen) => "stuck_open",
            Self::Misbehaves(DoorCause::ClosesOnPass) => "closes_on_pass",
            Self::Misbehaves(DoorCause::Error) => "error",
            Self::Misbehaves(DoorCause::Silent) => "silent",
            Self::Slow { .. } => "slow",
        }
    }

    /// Its parameters, as [`DoorFault::parse`] reads them.
    #[must_use]
    pub fn params(&self) -> Value {
        match self {
            Self::Misbehaves(_) => Value::Null,
            Self::Slow { open_ms, close_ms } => {
                json!({ "open_ms": open_ms, "close_ms": close_ms })
            }
        }
    }
}

/// `key` of `params`: whole ms from 1 to [`SLOWEST_MS`].
fn millis(params: &Map<String, Value>, key: &str) -> Result<u64, DoorFaultError> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .filter(|ms| (1..=SLOWEST_MS).contains(ms))
        .ok_or_else(|| {
            DoorFaultError::Params(format!(
                "{key} is a whole number of ms from 1 to {SLOWEST_MS}"
            ))
        })
}

/// A fault standing on a door, and since when by the caller's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandingFault {
    pub fault: DoorFault,
    pub since_ms: u64,
}

/// One door as the simulation sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorView {
    /// The door's placement id.
    pub equipment_id: String,
    /// Whether its leaf stands open; `None` while no robot has met the door, so it
    /// is not built yet.
    pub open: Option<bool>,
    /// The faults standing on it, its misbehaviour first.
    pub faults: Vec<StandingFault>,
}

#[derive(Debug, Default)]
struct Door {
    /// Built the first time a robot meets the door.
    world: Option<Arc<EquipmentWorld>>,
    misbehaves: Option<StandingFault>,
    slow: Option<StandingFault>,
}

impl Door {
    /// Has the built door do what its standing faults say.
    fn apply(&self, id: &str) {
        let Some(world) = &self.world else {
            return;
        };
        let cause = self.misbehaves.and_then(|s| match s.fault {
            DoorFault::Misbehaves(cause) => Some(cause),
            DoorFault::Slow { .. } => None,
        });
        world.set_door_cause(id, cause);
        let (open_ms, close_ms) = match self.slow.map(|s| s.fault) {
            Some(DoorFault::Slow { open_ms, close_ms }) => (open_ms, close_ms),
            _ => (DOOR_OPEN_MS, DOOR_CLOSE_MS),
        };
        world.set_door_timing(id, open_ms, close_ms);
    }
}

/// The doors of one process. See the module documentation.
#[derive(Debug, Default)]
pub struct DoorWorld {
    doors: Mutex<BTreeMap<String, Door>>,
}

/// The process's doors.
static PROCESS: LazyLock<Arc<DoorWorld>> = LazyLock::new(Arc::default);

impl DoorWorld {
    /// The doors every simulated robot of this process passes.
    #[must_use]
    pub fn process() -> Arc<Self> {
        Arc::clone(&PROCESS)
    }

    /// A robot's way to the door `pass` names, and what it faces: the door, built
    /// from `pass` if no robot has met it yet.
    ///
    /// # Errors
    /// The door cannot be built from `pass`'s protocol.
    pub fn robot(&self, pass: &DoorPass) -> Result<(WorldPio, Facing), String> {
        let id = &pass.equipment_id;
        let mut doors = self.lock();
        let world = if let Some(world) = doors.get(id).and_then(|door| door.world.clone()) {
            world
        } else {
            let world = Arc::new(
                EquipmentWorld::new([PortSpec {
                    id: id.clone(),
                    protocol: pass.protocol.clone(),
                    comm_id: pass.comm_id.clone(),
                    material: false,
                }])
                .map_err(|e| format!("door {id:?}: {e}"))?,
            );
            let door = doors.entry(id.clone()).or_default();
            door.world = Some(Arc::clone(&world));
            door.apply(id);
            world
        };
        let pio = world.robot();
        let facing = pio.facing();
        if !facing.face(Some(id)) {
            return Err(format!("the door world has no door {id:?}"));
        }
        Ok((pio, facing))
    }

    /// Puts `fault` on door `id` at `now_ms`; putting it again replaces it.
    ///
    /// # Errors
    /// [`DoorFaultError::Standing`] while another misbehaviour stands on the door.
    pub fn put(&self, id: &str, fault: DoorFault, now_ms: u64) -> Result<(), DoorFaultError> {
        let mut doors = self.lock();
        let door = doors.entry(id.to_owned()).or_default();
        let standing = StandingFault {
            fault,
            since_ms: now_ms,
        };
        match fault {
            DoorFault::Misbehaves(_) => {
                if let Some(other) = door.misbehaves
                    && other.fault != fault
                {
                    return Err(DoorFaultError::Standing {
                        door: id.to_owned(),
                        fault: other.fault.name(),
                    });
                }
                door.misbehaves = Some(standing);
            }
            DoorFault::Slow { .. } => door.slow = Some(standing),
        }
        door.apply(id);
        Ok(())
    }

    /// Fixes fault `name` on door `id`; one that does not stand is fixed already.
    pub fn fix(&self, id: &str, name: &str) {
        let mut doors = self.lock();
        let Some(door) = doors.get_mut(id) else {
            return;
        };
        if name == "slow" {
            door.slow = None;
        } else if door.misbehaves.is_some_and(|s| s.fault.name() == name) {
            door.misbehaves = None;
        }
        door.apply(id);
        if door.world.is_none() && door.misbehaves.is_none() && door.slow.is_none() {
            doors.remove(id);
        }
    }

    /// Every door a robot has met or a fault stands on, by id.
    #[must_use]
    pub fn doors(&self) -> Vec<DoorView> {
        self.lock()
            .iter()
            .map(|(id, door)| DoorView {
                equipment_id: id.clone(),
                open: door.world.as_ref().and_then(|w| w.door_is_open(id)),
                faults: door.misbehaves.into_iter().chain(door.slow).collect(),
            })
            .collect()
    }

    /// The doors are plain data, valid after a panic elsewhere.
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Door>> {
        self.doors.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
