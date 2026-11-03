//! Equipment that stays put while robots come and go: the simulated world's ports,
//! shared by every virtual robot that works at them.
//!
//! A port keeps the equipment's side of its protocol for both ways a payload can
//! go, and the material that says whether the payload is on it, so a payload one
//! robot leaves is there for the next. Which side answers is chosen whenever the
//! robot's lines are down, by where the payload is: equipment holding one hands it
//! over, empty equipment takes one. A port whose protocol charges is a charger
//! instead, which moves no payload ([`SimCharger`]); its output and the end of its
//! charge are shared with whatever simulates the battery
//! ([`EquipmentWorld::charger`]). A port whose protocol passes a door is a door
//! instead ([`SimDoor`]), which robots pass through one at a time and which the
//! simulation can make misbehave ([`EquipmentWorld::set_door_cause`]); the two
//! ports of one door share its radio address, so a door is one port here. A port
//! whose protocol trades no signals never answers: only its payload is there, for
//! the robot's transfer device and payload sensors.
//!
//! A robot reaches the ports through its own [`WorldPio`]. A radio peer is found
//! by its address. An infrared peer carries no address, so it is the port the robot
//! faces, which whoever moves the robot sets through [`Facing`].
//!
//! A port talks to one robot at a time: the robot that raises its lines holds the
//! port until it drops them, and any other robot hears nothing meanwhile. A holder
//! that stops talking altogether is let go once it has been silent for
//! [`HOLDER_SILENT_MS`] by the world's monotonic clock, however many others read
//! meanwhile.
//!
//! The device thread never waits on a port. A read that finds the port busy
//! answering another thread hears the port's last answer to that robot again: a
//! moment's contention is no news from the equipment, and must not read as the
//! link dropping, which stops a robot mid-transfer. Past [`BUSY_HOLD_MS`] since
//! that answer the port is out of reach, so contention never hides a port that is
//! really gone. See ADR-085.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Instant;

use probe_device::{PioMedium, PioPeer};
use probe_handshake::{
    ConvertError, Direction, DoorCause, Plan, PlanError, Scenario, SimCharger, SimDoor,
    SimEquipment,
};
use probe_world::protocol::PinnedProtocol;

use crate::{PioResponder, PioResponse};

/// How long a holder may stay silent before its port lets it go, in ms.
pub const HOLDER_SILENT_MS: u64 = 5_000;

/// How long a robot keeps hearing the port's last answer while the port is busy
/// answering another thread, in ms: five reads at the module's 50 Hz.
pub const BUSY_HOLD_MS: u64 = 100;

/// [`Facing`]'s value when the robot faces no port.
const FACING_NONE: usize = usize::MAX;

const OUT_OF_REACH: PioResponse = PioResponse {
    inputs: 0,
    reachable: false,
};

/// One equipment port as the world is built with it.
#[derive(Debug, Clone)]
pub struct PortSpec {
    /// Unique within the world.
    pub id: String,
    /// The protocol the port keeps, with its timeout overrides written in.
    pub protocol: PinnedProtocol,
    /// The port's radio address; `None` for an infrared port.
    pub comm_id: Option<String>,
    /// The payload is on the port at the start; a charger has none.
    pub material: bool,
}

/// What a charger shares with whatever simulates the battery it charges.
#[derive(Debug, Clone)]
pub struct ChargerLink {
    /// On while the charger delivers power.
    pub output: Arc<AtomicBool>,
    /// Set when the charge is done, as a full battery says.
    pub done: Arc<AtomicBool>,
}

/// Why a world could not be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorldError {
    /// Two ports share an id.
    #[error("port {0:?} is listed twice")]
    DuplicatePort(String),
    /// Two radio ports share an address, so a robot could not tell them apart.
    #[error("ports {0:?} and {1:?} share a radio address")]
    SharedAddress(String, String),
    /// The port's protocol passes a door without saying which signals show the
    /// door open and closed, or without waiting for it open before the pass and
    /// closed after it.
    #[error("port {0:?}: the door's protocol does not show where the door stands")]
    UnreadableDoor(String),
    /// The port's protocol cannot run.
    #[error("port {port:?}: {source}")]
    Protocol {
        /// The port.
        port: String,
        /// Why.
        source: ConvertError,
    },
}

/// The ports of one simulated world. See the module documentation.
#[derive(Debug)]
pub struct EquipmentWorld {
    ports: Vec<Port>,
    next_robot: AtomicU32,
    clock: Clock,
}

/// The world's monotonic time, in ms.
struct Clock(Box<dyn Fn() -> u64 + Send + Sync>);

impl std::fmt::Debug for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clock")
    }
}

#[derive(Debug)]
struct Port {
    id: String,
    /// `None` for equipment that trades no signals.
    peer: Option<PioPeer>,
    material: Arc<AtomicBool>,
    state: Mutex<PortState>,
}

#[derive(Debug)]
struct PortState {
    /// The side that hands the payload to a robot; `None` when the protocol never
    /// moves it that way.
    hands_over: Option<SimEquipment>,
    /// The side that takes the payload from a robot.
    takes: Option<SimEquipment>,
    /// Which of the two answers: a robot receiving is answered by `hands_over`.
    active: Direction,
    /// The port is a charger, and this answers instead of either side.
    charger: Option<SimCharger>,
    /// The port is a door, and this answers instead of either side.
    door: Option<SimDoor>,
    /// The robot the port is talking to.
    holder: Option<u32>,
    /// When the holder last read, by the world's clock.
    heard_ms: u64,
}

impl EquipmentWorld {
    /// A world with `ports`, timed by the host's monotonic clock.
    ///
    /// # Errors
    /// [`WorldError`] for a repeated port id, two radio ports on one address, or a
    /// protocol that cannot run.
    pub fn new(ports: impl IntoIterator<Item = PortSpec>) -> Result<Self, WorldError> {
        let epoch = Instant::now();
        Self::with_clock(ports, move || {
            u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
        })
    }

    /// A world with `ports`, timed by `clock`: monotonic ms, read on every answer
    /// from the device thread, so it must neither block nor allocate.
    ///
    /// # Errors
    /// As [`EquipmentWorld::new`].
    pub fn with_clock(
        ports: impl IntoIterator<Item = PortSpec>,
        clock: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Result<Self, WorldError> {
        let mut built: Vec<Port> = Vec::new();
        for spec in ports {
            let port = Port::build(spec)?;
            if built.iter().any(|p| p.id == port.id) {
                return Err(WorldError::DuplicatePort(port.id));
            }
            if port.peer.is_some_and(|peer| peer.medium() == PioMedium::Rf)
                && let Some(other) = built.iter().find(|p| p.peer == port.peer)
            {
                return Err(WorldError::SharedAddress(other.id.clone(), port.id));
            }
            built.push(port);
        }
        Ok(Self {
            ports: built,
            next_robot: AtomicU32::new(0),
            clock: Clock(Box::new(clock)),
        })
    }

    /// A new robot's way to the ports: a [`PioResponder`] for its virtual PIO module.
    #[must_use]
    pub fn robot(self: &Arc<Self>) -> WorldPio {
        WorldPio {
            world: Arc::clone(self),
            robot: self.next_robot.fetch_add(1, Ordering::Relaxed),
            facing: Facing {
                world: Arc::clone(self),
                port: Arc::new(AtomicUsize::new(FACING_NONE)),
            },
            last: None,
        }
    }

    /// What charger `id` shares with the battery it charges; `None` for a port the
    /// world does not have or one that does not charge.
    #[must_use]
    pub fn charger(&self, id: &str) -> Option<ChargerLink> {
        let port = self.port(id)?;
        let state = lock(&port.state);
        state.charger.as_ref().map(|charger| ChargerLink {
            output: charger.output(),
            done: charger.done(),
        })
    }

    /// The material of port `id`, shared with whatever moves its payload; `None`
    /// for a port the world does not have.
    #[must_use]
    pub fn material(&self, id: &str) -> Option<Arc<AtomicBool>> {
        self.port(id).map(|p| Arc::clone(&p.material))
    }

    /// Makes port `id` behave as `scenario` says, from its next answer on. Returns
    /// `false` for a port the world does not have.
    pub fn set_scenario(&self, id: &str, scenario: Scenario) -> bool {
        let Some(port) = self.port(id) else {
            return false;
        };
        let mut guard = lock(&port.state);
        let state = &mut *guard;
        for side in [&mut state.hands_over, &mut state.takes] {
            if let Some(equipment) = side.take() {
                *side = Some(equipment.with_scenario(scenario));
            }
        }
        if let Some(charger) = state.charger.take() {
            state.charger = Some(charger.with_scenario(scenario));
        }
        true
    }

    /// Has port `id` answer `response_ms` late from its next answer on, in place of
    /// [`probe_handshake::sim::RESPONSE_MS`]: its equipment shows each change of its
    /// lines that long after deciding on it, and a charger or a door acts on a
    /// change of the robot's lines that long after it; `0` answers at once. Returns
    /// `false` for a port the world does not have.
    pub fn set_response_ms(&self, id: &str, response_ms: u64) -> bool {
        let Some(port) = self.port(id) else {
            return false;
        };
        let mut guard = lock(&port.state);
        let state = &mut *guard;
        for side in [&mut state.hands_over, &mut state.takes] {
            if let Some(equipment) = side.take() {
                *side = Some(equipment.with_response_ms(response_ms));
            }
        }
        if let Some(charger) = state.charger.take() {
            state.charger = Some(charger.with_response_ms(response_ms));
        }
        if let Some(door) = state.door.as_mut() {
            door.set_response_ms(response_ms);
        }
        true
    }

    /// Makes door `id` misbehave as `cause` says from its next answer on, or keep
    /// to its protocol on `None`. Returns `false` for a port the world does not
    /// have or one that is no door.
    pub fn set_door_cause(&self, id: &str, cause: Option<DoorCause>) -> bool {
        self.with_door(id, |door| door.set_cause(cause))
    }

    /// Has door `id` open in `open_ms` and close in `close_ms` from the next move
    /// of its leaf. Returns `false` for a port the world does not have or one that
    /// is no door.
    pub fn set_door_timing(&self, id: &str, open_ms: u64, close_ms: u64) -> bool {
        self.with_door(id, |door| door.set_timing(open_ms, close_ms))
    }

    /// Whether door `id` stands open; `None` for a port the world does not have or
    /// one that is no door.
    #[must_use]
    pub fn door_is_open(&self, id: &str) -> Option<bool> {
        let port = self.port(id)?;
        lock(&port.state).door.as_ref().map(SimDoor::is_open)
    }

    fn with_door(&self, id: &str, change: impl FnOnce(&mut SimDoor)) -> bool {
        let Some(port) = self.port(id) else {
            return false;
        };
        lock(&port.state).door.as_mut().map(change).is_some()
    }

    fn port(&self, id: &str) -> Option<&Port> {
        self.ports.iter().find(|p| p.id == id)
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.ports.iter().position(|p| p.id == id)
    }
}

impl Port {
    fn build(spec: PortSpec) -> Result<Self, WorldError> {
        let material = Arc::new(AtomicBool::new(spec.material));
        match Plan::from_protocol(&spec.protocol, spec.comm_id.as_deref(), None, 0) {
            Ok(plan) => {
                let door = SimDoor::new(&plan);
                if plan.pass_index().is_some() && door.is_none() {
                    return Err(WorldError::UnreadableDoor(spec.id));
                }
                return Ok(Self {
                    id: spec.id,
                    peer: plan.peer,
                    material,
                    state: Mutex::new(PortState {
                        hands_over: None,
                        takes: None,
                        active: Direction::Receive,
                        charger: SimCharger::new(&plan),
                        door,
                        holder: None,
                        heard_ms: 0,
                    }),
                });
            }
            Err(ConvertError::NoTransfer) => {}
            Err(source) => {
                return Err(WorldError::Protocol {
                    port: spec.id,
                    source,
                });
            }
        }
        let sides = equipment(&spec, Direction::Receive, &material).and_then(|hands_over| {
            equipment(&spec, Direction::Deliver, &material).map(|takes| (hands_over, takes))
        });
        let (hands_over, takes) = match sides {
            Ok(sides) => sides,
            Err(source) => {
                return Err(WorldError::Protocol {
                    port: spec.id,
                    source,
                });
            }
        };
        let Some(peer) = hands_over
            .as_ref()
            .or(takes.as_ref())
            .map(|(peer, _)| *peer)
        else {
            return Err(WorldError::Protocol {
                port: spec.id,
                source: ConvertError::Plan(PlanError::NoBranchForDirection),
            });
        };
        let answers = |side: Option<(Option<PioPeer>, SimEquipment)>| {
            side.filter(|_| peer.is_some()).map(|(_, e)| e)
        };
        Ok(Self {
            id: spec.id,
            peer,
            material,
            state: Mutex::new(PortState {
                hands_over: answers(hands_over),
                takes: answers(takes),
                active: if spec.material {
                    Direction::Receive
                } else {
                    Direction::Deliver
                },
                charger: None,
                door: None,
                holder: None,
                heard_ms: 0,
            }),
        })
    }
}

/// The equipment's side of `spec` for a robot moving the payload `direction`, with
/// its PIO peer, if it trades signals; `None` when the protocol has no branch going
/// that way.
///
/// A one-way protocol builds the same side both ways, since its body does not say
/// which way it goes: equipment keeping it with the payload in the wrong place stalls,
/// as the real one would.
fn equipment(
    spec: &PortSpec,
    direction: Direction,
    material: &Arc<AtomicBool>,
) -> Result<Option<(Option<PioPeer>, SimEquipment)>, ConvertError> {
    let plan =
        match Plan::from_protocol(&spec.protocol, spec.comm_id.as_deref(), Some(direction), 0) {
            Ok(plan) => plan,
            Err(ConvertError::Plan(PlanError::NoBranchForDirection)) => return Ok(None),
            Err(e) => return Err(e),
        };
    let mut side = SimEquipment::new(&plan, Arc::clone(material));
    if let Some(ours) = plan.branches.iter().position(|b| !b.opposite) {
        side = side.with_branch(ours);
    }
    Ok(Some((plan.peer, side)))
}

/// A port's state is plain data, valid after a panic elsewhere, so a poisoned lock
/// is taken as it is.
fn lock(state: &Mutex<PortState>) -> MutexGuard<'_, PortState> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One robot's way to the world's ports. See the module documentation.
#[derive(Debug)]
pub struct WorldPio {
    world: Arc<EquipmentWorld>,
    robot: u32,
    facing: Facing,
    /// The last answer a port gave this robot: the port's index, the answer and
    /// when, for a read that finds the port busy.
    last: Option<(usize, PioResponse, u64)>,
}

impl WorldPio {
    /// The robot's [`Facing`], for whoever moves the robot.
    #[must_use]
    pub fn facing(&self) -> Facing {
        self.facing.clone()
    }

    /// Port `index`'s answer to `outputs`. See the module documentation.
    fn answer(&mut self, index: usize, outputs: u8) -> PioResponse {
        let port = &self.world.ports[index];
        let now = (self.world.clock.0)();
        let mut state = match port.state.try_lock() {
            Ok(state) => state,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return match self.last {
                    Some((last, answer, at))
                        if last == index && now.saturating_sub(at) < BUSY_HOLD_MS =>
                    {
                        answer
                    }
                    _ => OUT_OF_REACH,
                };
            }
        };
        let answer = self.answer_held(&mut state, port, outputs, now);
        self.last = Some((index, answer, now));
        answer
    }

    /// [`WorldPio::answer`] with the port's state in hand.
    fn answer_held(
        &self,
        state: &mut PortState,
        port: &Port,
        outputs: u8,
        now: u64,
    ) -> PioResponse {
        if state.holder.is_some_and(|holder| holder != self.robot)
            && now.saturating_sub(state.heard_ms) < HOLDER_SILENT_MS
        {
            return OUT_OF_REACH;
        }
        if outputs == 0 {
            state.holder = None;
            state.active = if port.material.load(Ordering::Acquire) {
                Direction::Receive
            } else {
                Direction::Deliver
            };
        } else {
            state.holder = Some(self.robot);
            state.heard_ms = now;
        }
        let inputs = if let Some(charger) = state.charger.as_mut() {
            charger.respond_at(outputs, now)
        } else if let Some(door) = state.door.as_mut() {
            door.respond(outputs, now)
        } else {
            let side = match state.active {
                Direction::Receive => state.hands_over.as_mut(),
                Direction::Deliver => state.takes.as_mut(),
            };
            // A port whose protocol never moves the payload this way stands idle with
            // its lines down, as equipment with nothing to do.
            side.map_or(Some(0), |equipment| equipment.respond_at(outputs, now))
        };
        inputs.map_or(OUT_OF_REACH, |inputs| PioResponse {
            inputs,
            reachable: true,
        })
    }
}

impl PioResponder for WorldPio {
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse {
        let ports = &self.world.ports;
        let index = match peer.medium() {
            PioMedium::Rf => ports.iter().position(|p| p.peer == Some(*peer)),
            PioMedium::Ir => Some(self.facing.port.load(Ordering::Acquire)).filter(|&i| {
                ports
                    .get(i)
                    .and_then(|p| p.peer)
                    .is_some_and(|p| p.medium() == PioMedium::Ir)
            }),
        };
        index.map_or(OUT_OF_REACH, |index| self.answer(index, outputs))
    }
}

/// Which port a robot faces: the infrared peer its PIO module reaches, and the port
/// its transfer device moves a payload to or from.
#[derive(Debug, Clone)]
pub struct Facing {
    world: Arc<EquipmentWorld>,
    port: Arc<AtomicUsize>,
}

impl Facing {
    /// The robot now faces port `id`, or none. Returns `false`, facing none, for a
    /// port the world does not have.
    #[must_use]
    pub fn face(&self, id: Option<&str>) -> bool {
        let index = id.and_then(|id| self.world.index(id));
        self.port
            .store(index.unwrap_or(FACING_NONE), Ordering::Release);
        index.is_some() || id.is_none()
    }

    /// The material of the port faced, if any.
    #[must_use]
    pub fn material(&self) -> Option<Arc<AtomicBool>> {
        self.world
            .ports
            .get(self.port.load(Ordering::Acquire))
            .map(|p| Arc::clone(&p.material))
    }
}

#[cfg(test)]
mod tests;
