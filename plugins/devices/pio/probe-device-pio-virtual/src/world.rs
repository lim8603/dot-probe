//! Equipment that stays put while robots come and go: the simulated world's ports,
//! shared by every virtual robot that works at them.
//!
//! A port keeps the equipment's side of its protocol for both ways a payload can
//! go, and the material that says whether the payload is on it, so a payload one
//! robot leaves is there for the next. Which side answers is chosen whenever the
//! robot's lines are down, by where the payload is: equipment holding one hands it
//! over, empty equipment takes one.
//!
//! A robot reaches the ports through its own [`WorldPio`]. A radio peer is found
//! by its address. An infrared peer carries no address, so it is the port the robot
//! faces, which whoever moves the robot sets through [`Facing`].
//!
//! A port talks to one robot at a time: the robot that raises its lines holds the
//! port until it drops them, and any other robot hears nothing meanwhile. A holder
//! that stops talking altogether is let go after [`STALE_READS`] reads by others.
//! The device thread never waits on a port: a port another thread is answering
//! right then is out of reach for that read. See ADR-085.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

use probe_device::{PioMedium, PioPeer};
use probe_handshake::{ConvertError, Direction, Plan, PlanError, Scenario, SimEquipment};
use probe_world::protocol::PinnedProtocol;

use crate::{PioResponder, PioResponse};

/// Reads by other robots after which a port lets go of a holder that has stopped
/// talking to it: 5 s at the module's 50 Hz.
pub const STALE_READS: u32 = 250;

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
    /// The payload is on the port at the start.
    pub material: bool,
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
}

#[derive(Debug)]
struct Port {
    id: String,
    peer: PioPeer,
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
    /// The robot the port is talking to.
    holder: Option<u32>,
    /// Reads by other robots since the holder last read.
    stale: u32,
}

impl EquipmentWorld {
    /// A world with `ports`.
    ///
    /// # Errors
    /// [`WorldError`] for a repeated port id, two radio ports on one address, or a
    /// protocol that cannot run.
    pub fn new(ports: impl IntoIterator<Item = PortSpec>) -> Result<Self, WorldError> {
        let mut built: Vec<Port> = Vec::new();
        for spec in ports {
            let port = Port::build(spec)?;
            if built.iter().any(|p| p.id == port.id) {
                return Err(WorldError::DuplicatePort(port.id));
            }
            if port.peer.medium() == PioMedium::Rf
                && let Some(other) = built.iter().find(|p| p.peer == port.peer)
            {
                return Err(WorldError::SharedAddress(other.id.clone(), port.id));
            }
            built.push(port);
        }
        Ok(Self {
            ports: built,
            next_robot: AtomicU32::new(0),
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
        }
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
        true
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
        Ok(Self {
            id: spec.id,
            peer,
            material,
            state: Mutex::new(PortState {
                hands_over: hands_over.map(|(_, e)| e),
                takes: takes.map(|(_, e)| e),
                active: if spec.material {
                    Direction::Receive
                } else {
                    Direction::Deliver
                },
                holder: None,
                stale: 0,
            }),
        })
    }
}

/// The equipment's side of `spec` for a robot moving the payload `direction`, with
/// its PIO peer; `None` when the protocol has no branch going that way.
///
/// A one-way protocol builds the same side both ways, since its body does not say
/// which way it goes: equipment keeping it with the payload in the wrong place stalls,
/// as the real one would.
fn equipment(
    spec: &PortSpec,
    direction: Direction,
    material: &Arc<AtomicBool>,
) -> Result<Option<(PioPeer, SimEquipment)>, ConvertError> {
    let plan = match Plan::from_protocol(&spec.protocol, spec.comm_id.as_deref(), direction, 0) {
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
}

impl WorldPio {
    /// The robot's [`Facing`], for whoever moves the robot.
    #[must_use]
    pub fn facing(&self) -> Facing {
        self.facing.clone()
    }

    fn answer(&self, port: &Port, outputs: u8) -> PioResponse {
        let mut state = match port.state.try_lock() {
            Ok(state) => state,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return OUT_OF_REACH,
        };
        match state.holder {
            Some(holder) if holder == self.robot => state.stale = 0,
            Some(_) if state.stale < STALE_READS => {
                state.stale += 1;
                return OUT_OF_REACH;
            }
            _ => {
                state.holder = None;
                state.stale = 0;
            }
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
        }
        let side = match state.active {
            Direction::Receive => state.hands_over.as_mut(),
            Direction::Deliver => state.takes.as_mut(),
        };
        // A port whose protocol never moves the payload this way stands idle with its
        // lines down, as equipment with nothing to do.
        let inputs = side.map_or(Some(0), |equipment| equipment.respond(outputs));
        inputs.map_or(OUT_OF_REACH, |inputs| PioResponse {
            inputs,
            reachable: true,
        })
    }
}

impl PioResponder for WorldPio {
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse {
        let ports = &self.world.ports;
        let port = match peer.medium() {
            PioMedium::Rf => ports.iter().find(|p| p.peer == *peer),
            PioMedium::Ir => ports
                .get(self.facing.port.load(Ordering::Acquire))
                .filter(|p| p.peer.medium() == PioMedium::Ir),
        };
        port.map_or(OUT_OF_REACH, |port| self.answer(port, outputs))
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
