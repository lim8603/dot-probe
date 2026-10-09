//! The equipment a simulated robot works at: before each handshake the robot's
//! virtual PIO module and conveyor are put in front of a port built from the
//! task's step, with the payload where the task expects it, on the equipment for
//! a pick and off it for a drop.
//!
//! The port lasts as long as the task. A layout carries no equipment, and a
//! world whose ports outlast tasks and robots, so a payload one robot leaves is
//! there for the next, belongs to the simulator. See ADR-085.
//!
//! The device thread never waits for a new port: its responder takes the port
//! up on a read that finds the station free, and the port it gives up is dropped
//! by whoever sets up the next one, off the device thread.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use probe_device::PioPeer;
use probe_device_pio_virtual::world::{EquipmentWorld, Facing, PortSpec, WorldPio};
use probe_device_pio_virtual::{PioResponder, PioResponse};
use probe_fleet_interface::equipment::{EquipmentStep, TransferDirection};
use probe_handshake::Scenario;

use crate::factory::TransferPeer;

/// What the responder answers with no port set up.
const NO_PORT: PioResponse = PioResponse {
    inputs: 0,
    reachable: false,
};

/// The port the robot works at now. See the module documentation.
#[derive(Debug, Default)]
struct Station {
    /// The robot's way to the port set up last, until the responder takes it up;
    /// after that, the way to the port before, left here to be dropped.
    pio: Option<WorldPio>,
    /// `pio` is new and not yet taken up.
    fresh: bool,
    /// The port the robot faces.
    facing: Option<Facing>,
}

/// Sets up the ports a simulated robot works at. See the module documentation.
#[derive(Debug, Clone)]
pub struct SimulatedEquipment {
    station: Arc<Mutex<Station>>,
    scenario: Scenario,
}

impl SimulatedEquipment {
    /// Equipment whose ports behave as `scenario` says.
    #[must_use]
    pub fn new(scenario: Scenario) -> Self {
        Self {
            station: Arc::new(Mutex::new(Station::default())),
            scenario,
        }
    }

    /// The equipment side of the robot's virtual PIO module.
    #[must_use]
    pub fn responder(&self) -> StationPio {
        StationPio {
            station: Arc::clone(&self.station),
            current: None,
        }
    }

    /// Where the robot's virtual conveyor moves its payload: the port it faces.
    #[must_use]
    pub fn transfer_peer(&self) -> TransferPeer {
        let station = Arc::clone(&self.station);
        Box::new(move || lock(&station).facing.as_ref().and_then(Facing::material))
    }

    /// Puts the robot in front of the port of `step`, behaving as the equipment's
    /// scenario says.
    ///
    /// # Errors
    /// The step runs no handshake, or its port cannot be built.
    pub fn set_up(&self, step: &EquipmentStep) -> Result<(), String> {
        self.set_up_as(step, self.scenario)
    }

    /// [`SimulatedEquipment::set_up`] with the port behaving as `scenario` says.
    ///
    /// # Errors
    /// As [`SimulatedEquipment::set_up`].
    pub fn set_up_as(&self, step: &EquipmentStep, scenario: Scenario) -> Result<(), String> {
        let protocol = step
            .protocol
            .clone()
            .ok_or("the step runs no handshake: it carries no protocol")?;
        let world = Arc::new(
            EquipmentWorld::new([PortSpec {
                id: step.port.clone(),
                protocol,
                comm_id: step.comm_id.clone(),
                material: step.direction == Some(TransferDirection::Receive),
            }])
            .map_err(|e| e.to_string())?,
        );
        world.set_scenario(&step.port, scenario);
        let pio = world.robot();
        let facing = pio.facing();
        if !facing.face(Some(&step.port)) {
            return Err(format!("the world has no port {:?}", step.port));
        }
        let mut station = lock(&self.station);
        station.pio = Some(pio);
        station.fresh = true;
        station.facing = Some(facing);
        Ok(())
    }
}

/// The equipment side of a virtual PIO module on a simulated robot: the port
/// set up last. See the module documentation.
#[derive(Debug)]
pub struct StationPio {
    station: Arc<Mutex<Station>>,
    current: Option<WorldPio>,
}

impl PioResponder for StationPio {
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse {
        if let Ok(mut station) = self.station.try_lock()
            && station.fresh
        {
            std::mem::swap(&mut self.current, &mut station.pio);
            station.fresh = false;
        }
        self.current
            .as_mut()
            .map_or(NO_PORT, |pio| pio.respond(peer, outputs))
    }
}

/// The station is plain data, valid after a panic elsewhere.
fn lock(station: &Mutex<Station>) -> MutexGuard<'_, Station> {
    station.lock().unwrap_or_else(PoisonError::into_inner)
}
