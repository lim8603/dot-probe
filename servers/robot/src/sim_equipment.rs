//! The equipment a simulated robot works at: before each handshake the robot's
//! virtual PIO module and conveyor are put in front of a port built from the
//! task's step, with the payload where the task expects it, on the equipment for
//! a pick and off it for a drop, unless the scenario misplaces it
//! ([`Scenario::Misplaced`]).
//!
//! Under [`Scenario::Midway`] a payload stops part way: the robot's device takes it as far
//! as it goes and its load sensor reads the end, while the port reads what it did before.
//! The equipment takes it the rest of the way once the robot is told to finish the
//! transfer from there ([`EquipmentStep::midway`]).
//!
//! The port lasts as long as the task. A layout carries no equipment, and a
//! world whose ports outlast tasks and robots, so a payload one robot leaves is
//! there for the next, belongs to the simulator. See ADR-085.
//!
//! A simulation has a port behave another way while it runs ([`PortScenarios`]), as
//! equipment that fails and is mended, and has a person move the payload by hand
//! ([`SimulatedEquipment::move_payload`]). See ADR-101.
//!
//! A charger a charging step sets up is wired to the robot's battery through its
//! charge contactor ([`ChargeCircuit`]): the pack charges while the charger's
//! output is on and the contactor closed, and a full pack ends the charge.
//!
//! A door on the task's route is set up the same way before the robot runs its
//! protocol in front of it, from the process's door world ([`DoorWorld`]), which
//! every robot of the process shares; the charger stays wired meanwhile.
//!
//! The device thread never waits for a new port: its responder takes the port
//! up on a read that finds the station free, and the port it gives up is dropped
//! by whoever sets up the next one, off the device thread. The battery takes up
//! a newly wired charger the same way.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, IdentificationCapability,
    PayloadSensorPort, PioPeer, SensorHealth, SensorStatus,
};
use probe_device_bms_virtual::ChargeSupply;
use probe_device_link_virtual::LinkCause;
use probe_device_pio_virtual::world::{ChargerLink, EquipmentWorld, Facing, PortSpec, WorldPio};
use probe_device_pio_virtual::{PioResponder, PioResponse};
use probe_fleet_interface::equipment::{DoorPass, EquipmentStep, TransferDirection};
use probe_handshake::Scenario;

use crate::factory::{PortSide, TransferPeer};
use crate::sim_doors::DoorWorld;

pub mod reader;

use reader::VirtualIdentifierReader;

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
    /// Its load surface above the floor at its contact node, in mm, when the step
    /// gave it.
    surface_mm: Option<i32>,
    /// What the robot's transfer device moves the payload to or from in the port's place,
    /// for one that stops part way: the port goes on reading as before.
    part_way: Option<Arc<AtomicBool>>,
    /// What the payload a pick takes on there reads as.
    label: Option<String>,
    /// The port takes and gives payloads: neither a charger's nor a door's.
    hands_over: bool,
}

/// How ports behave where a simulation says so, by port id, in place of the scenario of
/// the robot that works there: from the next work at the port on.
#[derive(Debug, Default)]
pub struct PortScenarios(Mutex<BTreeMap<String, (String, Scenario)>>);

/// The process's ports.
static PORTS: LazyLock<Arc<PortScenarios>> = LazyLock::new(Arc::default);

impl PortScenarios {
    /// The ports every simulated robot of this process works at.
    #[must_use]
    pub fn process() -> Arc<Self> {
        Arc::clone(&PORTS)
    }

    /// Has `port` behave as `scenario` says, as [`Scenario`] is written.
    ///
    /// # Errors
    /// No such scenario; the port behaves as before then.
    pub fn put(&self, port: &str, scenario: &str) -> Result<(), String> {
        let parsed = scenario.parse()?;
        let said = (scenario.trim().to_owned(), parsed);
        self.lock().insert(port.to_owned(), said);
        Ok(())
    }

    /// Has `port` behave as each robot's own scenario says again.
    pub fn clear(&self, port: &str) {
        self.lock().remove(port);
    }

    /// The ports a scenario stands on, each with the scenario as it was written.
    #[must_use]
    pub fn standing(&self) -> Vec<(String, String)> {
        let ports = self.lock();
        let said = ports.iter().map(|(port, (said, _))| (port, said));
        said.map(|(port, said)| (port.clone(), said.clone()))
            .collect()
    }

    fn of(&self, port: &str) -> Option<Scenario> {
        self.lock().get(port).map(|(_, scenario)| *scenario)
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, (String, Scenario)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where a person puts a payload they move by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovedTo {
    /// Onto the robot.
    Robot,
    /// Onto the port the robot faces.
    Port,
    /// Off both.
    Away,
}

/// Sets up the ports a simulated robot works at. See the module documentation.
#[derive(Debug, Clone)]
pub struct SimulatedEquipment {
    station: Arc<Mutex<Station>>,
    /// The robot's lines as the equipment last saw them.
    robot_lines: Arc<AtomicU8>,
    scenario: Scenario,
    /// How long a port's equipment takes to show each change of its lines, in ms.
    response_ms: u64,
    /// Where a charger set up for a charging step is wired.
    circuit: Option<ChargeCircuit>,
    /// The doors on its routes.
    doors: Arc<DoorWorld>,
    /// The ports that behave otherwise than `scenario`.
    ports: Arc<PortScenarios>,
    /// Whether the robot carries a payload, as its load sensor reads.
    carried: Arc<AtomicBool>,
}

impl SimulatedEquipment {
    /// Equipment whose ports behave as `scenario` says, passing the process's
    /// doors.
    #[must_use]
    pub fn new(scenario: Scenario) -> Self {
        Self {
            station: Arc::new(Mutex::new(Station::default())),
            robot_lines: Arc::default(),
            scenario,
            response_ms: probe_handshake::sim::RESPONSE_MS,
            circuit: None,
            doors: DoorWorld::process(),
            ports: PortScenarios::process(),
            carried: Arc::default(),
        }
    }

    /// Has each port it sets up answer `response_ms` late, in place of
    /// [`probe_handshake::sim::RESPONSE_MS`]: equipment shows each change of its
    /// lines that long after deciding on it, a charger acts on a change of the
    /// robot's lines that long after it; `0` answers on the cycle it reads the
    /// robot's lines. Doors keep the door world's own.
    #[must_use]
    pub fn with_response_ms(mut self, response_ms: u64) -> Self {
        self.response_ms = response_ms;
        self
    }

    /// Passes the doors of `doors` in place of the process's.
    #[must_use]
    pub fn with_doors(mut self, doors: Arc<DoorWorld>) -> Self {
        self.doors = doors;
        self
    }

    /// Works at the ports of `ports` in place of the process's.
    #[must_use]
    pub fn with_ports(mut self, ports: Arc<PortScenarios>) -> Self {
        self.ports = ports;
        self
    }

    /// Wires each charger it sets up into `circuit`, and unwires it once a port
    /// that does not charge is set up.
    #[must_use]
    pub fn charging(mut self, circuit: ChargeCircuit) -> Self {
        self.circuit = Some(circuit);
        self
    }

    /// The equipment side of the robot's virtual PIO module.
    #[must_use]
    pub fn responder(&self) -> StationPio {
        StationPio {
            station: Arc::clone(&self.station),
            robot_lines: Arc::clone(&self.robot_lines),
            current: None,
        }
    }

    /// The robot's lines as the equipment last saw them.
    #[must_use]
    pub fn robot_lines(&self) -> Arc<AtomicU8> {
        Arc::clone(&self.robot_lines)
    }

    /// Where the robot's virtual transfer device moves its payload: the port it
    /// faces.
    #[must_use]
    pub fn transfer_peer(&self) -> TransferPeer {
        self.peer_carrying(Arc::clone(&self.carried))
    }

    /// Where the virtual transfer device of one slot moves its payload, on a robot
    /// of several: the port it faces, and a place aboard that is that slot's alone.
    #[must_use]
    pub fn slot_peer(&self) -> TransferPeer {
        self.peer_carrying(Arc::default())
    }

    fn peer_carrying(&self, carried: Arc<AtomicBool>) -> TransferPeer {
        let station = Arc::clone(&self.station);
        TransferPeer {
            port: Box::new(move || {
                let station = lock(&station);
                let material = station.facing.as_ref().and_then(Facing::material)?;
                let material = station.part_way.clone().unwrap_or(material);
                Some(PortSide {
                    material,
                    surface_mm: station.surface_mm,
                })
            }),
            carried,
        }
    }

    /// A person moves the payload by hand, from wherever it is to `to`: the robot's load
    /// sensor and the port read it there from then on.
    ///
    /// # Errors
    /// The robot faces no port that takes a payload.
    pub fn move_payload(&self, to: MovedTo) -> Result<(), String> {
        let mut station = lock(&self.station);
        let port = station.facing.as_ref().and_then(Facing::material);
        let port = port.filter(|_| station.hands_over);
        if to == MovedTo::Port && port.is_none() {
            return Err("the robot faces no port that takes a payload".into());
        }
        if to == MovedTo::Away {
            station.label = None;
        }
        if let Some(port) = port {
            port.store(to == MovedTo::Port, Ordering::Release);
        }
        station.part_way = None;
        self.carried.store(to == MovedTo::Robot, Ordering::Release);
        Ok(())
    }

    /// A payload sensor `id` of the robot's, reading whether the port it faces
    /// holds a payload.
    #[must_use]
    pub fn payload_sensor(&self, id: impl Into<String>) -> VirtualPayloadSensor {
        VirtualPayloadSensor {
            id: id.into(),
            station: Arc::clone(&self.station),
            payload: None,
            connected: false,
            link: LinkCause::default(),
        }
    }

    /// A reader `id` of the robot's that can read `capabilities`, of the payload a
    /// pick took on at the port set up last.
    #[must_use]
    pub fn identifier_reader(
        &self,
        id: impl Into<String>,
        capabilities: IdentificationCapability,
    ) -> VirtualIdentifierReader {
        VirtualIdentifierReader::new(id.into(), Arc::clone(&self.station), capabilities)
    }

    /// Puts the robot in front of the port of `step`, behaving as its own scenario says
    /// ([`PortScenarios`]), and without one as the equipment's.
    ///
    /// # Errors
    /// The step runs no handshake, or its port cannot be built.
    pub fn set_up(&self, step: &EquipmentStep) -> Result<(), String> {
        let own = self.ports.of(&step.port);
        self.set_up_as(step, own.unwrap_or(self.scenario))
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
        // A charger holds no payload, misplaced or not.
        let misplaced = scenario == Scenario::Misplaced && step.direction.is_some();
        let material = (step.direction == Some(TransferDirection::Receive)) != misplaced;
        let stops = scenario == Scenario::Midway && !step.midway;
        // Equipment that keeps its protocol moves one that stands part way on as well.
        let finishes = scenario == Scenario::Normal && step.midway;
        let scenario = if finishes { Scenario::Midway } else { scenario };
        let world = Arc::new(
            EquipmentWorld::new([PortSpec {
                id: step.port.clone(),
                protocol,
                comm_id: step.comm_id.clone(),
                material,
            }])
            .map_err(|e| e.to_string())?,
        );
        world.set_scenario(&step.port, if stops { Scenario::Normal } else { scenario });
        world.set_response_ms(&step.port, self.response_ms);
        let pio = world.robot();
        let facing = pio.facing();
        if !facing.face(Some(&step.port)) {
            return Err(format!("the world has no port {:?}", step.port));
        }
        if let Some(circuit) = &self.circuit {
            circuit.wire(world.charger(&step.port));
        }
        let mut station = lock(&self.station);
        station.pio = Some(pio);
        station.fresh = true;
        station.facing = Some(facing);
        station.surface_mm = step.contact_offset.map(|offset| offset.z_mm);
        station.part_way = stops.then(|| Arc::new(AtomicBool::new(material)));
        station.label = (step.direction == Some(TransferDirection::Receive))
            .then(|| reader::label_of(&step.equipment_id, &step.port));
        station.hands_over = step.direction.is_some();
        Ok(())
    }

    /// Puts the robot in front of the door `pass` names.
    ///
    /// # Errors
    /// The door cannot be built from `pass`'s protocol.
    pub fn set_up_door(&self, pass: &DoorPass) -> Result<(), String> {
        let (pio, facing) = self.doors.robot(pass)?;
        let mut station = lock(&self.station);
        station.pio = Some(pio);
        station.fresh = true;
        station.facing = Some(facing);
        station.surface_mm = None;
        station.part_way = None;
        station.label = None;
        station.hands_over = false;
        Ok(())
    }
}

/// A payload sensor on a simulated robot: it reads whether the port the robot
/// faces, the port set up last, holds a payload. A sensor looking from the entry
/// node and one at the fork's root read alike here; when each is read is the
/// work's to say. The device thread does not wait for the station: while a set-up
/// holds it, the sensor keeps what it read last. Its [`LinkCause`] makes it go silent
/// or drop off. See ADR-101.
#[derive(Debug)]
pub struct VirtualPayloadSensor {
    id: String,
    station: Arc<Mutex<Station>>,
    payload: Option<bool>,
    connected: bool,
    link: LinkCause,
}

impl VirtualPayloadSensor {
    /// The sensor with its link `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }
}

impl DeviceInfo for VirtualPayloadSensor {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        20.0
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

impl DeviceDriver for VirtualPayloadSensor {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        if let Ok(station) = self.station.try_lock() {
            self.payload = station
                .facing
                .as_ref()
                .and_then(Facing::material)
                .map(|material| material.load(Ordering::Acquire));
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualPayloadSensor {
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
        Ok(())
    }
}

impl PayloadSensorPort for VirtualPayloadSensor {
    fn payload(&self) -> Option<bool> {
        self.payload
    }
}

/// The equipment side of a virtual PIO module on a simulated robot: the port
/// set up last. See the module documentation.
#[derive(Debug)]
pub struct StationPio {
    station: Arc<Mutex<Station>>,
    robot_lines: Arc<AtomicU8>,
    current: Option<WorldPio>,
}

impl PioResponder for StationPio {
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse {
        let before = self.robot_lines.swap(outputs, Ordering::AcqRel);
        if before != outputs {
            tracing::debug!(
                "the equipment sees the robot's lines go {before:08b} -> {outputs:08b}"
            );
        }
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

/// The circuit between a simulated robot's battery and the charger it works at,
/// through its charge contactor. See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct ChargeCircuit {
    /// On while the charge contactor is closed, as its bank shows.
    contactor: Arc<AtomicBool>,
    terminals: Arc<Mutex<Terminals>>,
}

/// The charger wired last, until the battery takes it up; after that, the one
/// before, left here to be dropped.
#[derive(Debug, Default)]
struct Terminals {
    charger: Option<ChargerLink>,
    fresh: bool,
}

impl ChargeCircuit {
    /// What the contactor bank sets while its charge contactor is closed.
    #[must_use]
    pub fn contactor(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.contactor)
    }

    /// The battery's end of the circuit.
    #[must_use]
    pub fn supply(&self) -> CircuitSupply {
        CircuitSupply {
            circuit: self.clone(),
            charger: None,
        }
    }

    /// Wires `charger` to the terminals in place of the one before; `None`
    /// leaves them bare.
    fn wire(&self, charger: Option<ChargerLink>) {
        let mut terminals = self
            .terminals
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        terminals.charger = charger;
        terminals.fresh = true;
    }
}

/// The battery's end of a [`ChargeCircuit`]: powered while the charger's output
/// is on and the charge contactor closed.
#[derive(Debug)]
pub struct CircuitSupply {
    circuit: ChargeCircuit,
    charger: Option<ChargerLink>,
}

impl ChargeSupply for CircuitSupply {
    fn powered(&mut self) -> bool {
        if let Ok(mut terminals) = self.circuit.terminals.try_lock()
            && terminals.fresh
        {
            std::mem::swap(&mut self.charger, &mut terminals.charger);
            terminals.fresh = false;
        }
        self.circuit.contactor.load(Ordering::Acquire)
            && self
                .charger
                .as_ref()
                .is_some_and(|charger| charger.output.load(Ordering::Acquire))
    }

    fn full(&mut self) {
        if let Some(charger) = &self.charger {
            charger.done.store(true, Ordering::Release);
        }
    }
}

/// The station is plain data, valid after a panic elsewhere.
fn lock(station: &Mutex<Station>) -> MutexGuard<'_, Station> {
    station.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use probe_device::contactor::{ContactorId, ContactorPort, ContactorState, RequestableState};
    use probe_device::{Connectable, DeviceDriver, PioCapability, PioPort, PowerStatePort};
    use probe_device_bms_virtual::VirtualBattery;
    use probe_device_contactor_virtual::VirtualContactorBank;
    use probe_device_pio_virtual::VirtualPio;
    use probe_fleet_interface::equipment::{EquipmentStep, TransferDirection};
    use probe_handshake::{Event, Executor, Failure, Inputs, Progress, Report, dispatch};
    use probe_world::protocol::{PinnedProtocol, ProtocolBody};

    use super::*;

    const CYCLE_MS: u64 = 20;
    /// Longer than the standard charger's run.
    const GIVE_UP_MS: u64 = 600_000;

    /// The first protocol a seed migration writes.
    fn seeded(name: &str) -> ProtocolBody {
        const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
        probe_world::protocol::seeded_body(SEED, name).unwrap()
    }

    /// The standard charger as the Solution seeds it.
    fn charger_body() -> ProtocolBody {
        seeded("Probe standard charger")
    }

    /// A step at `port` keeping `body`; a charging step names no direction.
    fn step(port: &str, body: ProtocolBody, direction: Option<TransferDirection>) -> EquipmentStep {
        EquipmentStep {
            slot: None,
            midway: false,
            already_docked: false,
            equipment_id: "equipment-1".into(),
            port: port.into(),
            contact_node: "N1".into(),
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction,
            protocol: Some(PinnedProtocol::new(
                "p-1".into(),
                2,
                "RF".into(),
                false,
                body,
            )),
            comm_id: Some("CHG01A".into()),
            retries: 0,
        }
    }

    /// A simulated robot's charging parts, wired as the factory wires them.
    struct Robot {
        equipment: SimulatedEquipment,
        pio: VirtualPio<StationPio>,
        battery: VirtualBattery,
        bank: VirtualContactorBank,
    }

    impl Robot {
        fn new(soc: f32) -> Self {
            let circuit = ChargeCircuit::default();
            // The handshake runs on a clock of its own, cycles apart, while the
            // ports answer by the host's: the charger answers at once.
            let equipment = SimulatedEquipment::new(Scenario::Normal)
                .with_response_ms(0)
                .charging(circuit.clone());
            let mut pio = VirtualPio::new(
                "pio",
                PioCapability::IR | PioCapability::RF,
                2,
                equipment.responder(),
            );
            let mut battery = VirtualBattery::new("bat", soc, 0.0)
                .with_charge_rate(0.01)
                .with_supply(Box::new(circuit.supply()));
            let mut bank =
                VirtualContactorBank::new("mc", 2).with_charge_mirror(circuit.contactor());
            pio.connect(Duration::ZERO).unwrap();
            battery.connect(Duration::ZERO).unwrap();
            bank.connect(Duration::ZERO).unwrap();
            Self {
                equipment,
                pio,
                battery,
                bank,
            }
        }

        /// Whether the bank reports its charge contactor closed.
        fn charge_closed(&self) -> bool {
            self.bank.latest_telemetry().is_some_and(|frame| {
                frame
                    .snapshots
                    .iter()
                    .any(|s| s.id == ContactorId::Charge && s.state == ContactorState::Closed)
            })
        }

        /// Sets up `step` and runs its handshake to its end, every device cycling
        /// once a cycle and a drive taking two; returns how it ended.
        fn work(&mut self, step: &EquipmentStep) -> Result<(), Failure> {
            self.equipment.set_up(step).unwrap();
            let plan = dispatch::plan_for(step).unwrap().unwrap();
            let mut executor = Executor::new(plan, 0).unwrap();
            let mut events = Vec::new();
            let mut drive: Option<Report> = None;
            let mut now = 0;
            while now < GIVE_UP_MS {
                self.pio.write().unwrap();
                self.pio.read().unwrap();
                self.bank.read().unwrap();
                self.battery.read().unwrap();
                let inputs = Inputs {
                    now_ms: now,
                    pio: self.pio.latest_sample(),
                    pio_current: true,
                    pio_read: now / CYCLE_MS,
                    own_load: Some(false),
                    drive,
                    transfer: None,
                    device_at_goal: true,
                    docked: true,
                    full_stop: false,
                    mode: probe_handshake::Mode::Automatic,
                    charge_contactor: Some(self.charge_closed()),
                };
                let out = executor.step(&inputs, &mut events);
                if let Some(result) = events.iter().find_map(|e| match e {
                    Event::Finished(result) => Some(*result),
                    _ => None,
                }) {
                    return result;
                }
                self.pio.select_peer(out.peer).unwrap();
                self.pio.set_outputs(out.lines);
                let request = if out.charge {
                    RequestableState::Closed
                } else {
                    RequestableState::Open
                };
                self.bank
                    .set_desired_state(ContactorId::Charge, request)
                    .unwrap();
                self.bank.write().unwrap();
                drive = out.drive.map(|order| Report {
                    id: order.id,
                    progress: if drive.is_some_and(|r| r.id == order.id) {
                        Progress::Done
                    } else {
                        Progress::Running
                    },
                });
                now += CYCLE_MS;
            }
            panic!("the handshake did not end in {GIVE_UP_MS} ms");
        }
    }

    #[test]
    fn a_charging_step_charges_the_battery_through_the_contactor_until_it_is_full() {
        let mut robot = Robot::new(0.5);
        assert_eq!(robot.work(&step("charger-1", charger_body(), None)), Ok(()));
        assert!(
            (robot.battery.soc() - 1.0).abs() < 1e-6,
            "{}",
            robot.battery.soc()
        );
        assert!(!robot.charge_closed());
        robot.battery.read().unwrap();
        assert!(!robot.battery.is_charging(), "the charge is over");
    }

    #[test]
    fn the_pack_draws_nothing_while_the_contactor_is_open_or_the_charger_is_off() {
        let circuit = ChargeCircuit::default();
        let mut supply = circuit.supply();
        let charger = ChargerLink {
            output: Arc::new(AtomicBool::new(false)),
            done: Arc::new(AtomicBool::new(false)),
        };
        assert!(!supply.powered(), "no charger wired");
        circuit.wire(Some(charger.clone()));
        charger.output.store(true, Ordering::Release);
        assert!(!supply.powered(), "the contactor is open");
        circuit.contactor().store(true, Ordering::Release);
        assert!(supply.powered());
        charger.output.store(false, Ordering::Release);
        assert!(!supply.powered(), "the charger is off");

        supply.full();
        assert!(charger.done.load(Ordering::Acquire));
        charger.output.store(true, Ordering::Release);
        circuit.wire(None);
        assert!(!supply.powered(), "unwired");
    }

    #[test]
    fn a_port_that_does_not_charge_unwires_the_charger_before_it() {
        let circuit = ChargeCircuit::default();
        let equipment = SimulatedEquipment::new(Scenario::Normal).charging(circuit.clone());
        equipment
            .set_up(&step("charger-1", charger_body(), None))
            .unwrap();
        assert!(circuit.terminals.lock().unwrap().charger.is_some());

        let transfer = seeded("Probe standard transfer IR");
        equipment
            .set_up(&step("stk-1", transfer, Some(TransferDirection::Receive)))
            .unwrap();
        assert!(circuit.terminals.lock().unwrap().charger.is_none());
    }

    #[test]
    fn a_door_on_the_route_is_set_up_in_front_of_the_robots_pio_module_and_shared() {
        use probe_device::{PioAddress, PioLink, PioPeer};
        use probe_fleet_interface::equipment::DoorPass;

        use crate::sim_doors::DoorWorld;

        const VALID: u8 = 1 << 0;
        const READY: u8 = 1 << 0;
        const CLOSED: u8 = 1 << 2;
        let pass = DoorPass {
            equipment_id: "door-1".into(),
            port: "door-1-a".into(),
            before: "N1".into(),
            after: "N2".into(),
            protocol: PinnedProtocol::new(
                "p-door".into(),
                1,
                "RF".into(),
                false,
                seeded("Probe standard door RF"),
            ),
            comm_id: Some("DOOR01".into()),
            retries: 0,
        };
        let doors = Arc::new(DoorWorld::default());
        let module = |equipment: &SimulatedEquipment| {
            let mut pio = VirtualPio::new("pio", PioCapability::RF, 0, equipment.responder());
            pio.connect(Duration::ZERO).unwrap();
            pio.select_peer(Some(
                PioPeer::rf(PioAddress::new(b"DOOR01").unwrap()).unwrap(),
            ))
            .unwrap();
            pio
        };
        let first = SimulatedEquipment::new(Scenario::Normal).with_doors(Arc::clone(&doors));
        let second = SimulatedEquipment::new(Scenario::Normal).with_doors(Arc::clone(&doors));
        let (mut first_pio, mut second_pio) = (module(&first), module(&second));
        first.set_up_door(&pass).unwrap();
        second.set_up_door(&pass).unwrap();

        // A module shows its lines once paired, from its second read, and the door
        // takes them in once they have stood its response time.
        let raise = |pio: &mut VirtualPio<StationPio>| {
            pio.set_outputs(VALID);
            for wait in [0, 0, probe_handshake::sim::RESPONSE_MS + 20] {
                std::thread::sleep(Duration::from_millis(wait));
                pio.write().unwrap();
                pio.read().unwrap();
            }
        };
        raise(&mut first_pio);
        let heard = first_pio.latest_sample().unwrap();
        assert_eq!(heard.link, PioLink::Connected);
        assert_eq!(heard.inputs, READY | CLOSED, "a closed door, ready");

        raise(&mut second_pio);
        assert_ne!(
            second_pio.latest_sample().unwrap().link,
            PioLink::Connected,
            "the one door, held by the robot that raised its lines first"
        );
    }

    /// The standard transfer protocol as the Solution seeds it.
    fn transfer_body() -> ProtocolBody {
        seeded("Probe standard transfer IR")
    }

    /// The standard transfer without signals as the Solution seeds it.
    fn signal_less_body() -> ProtocolBody {
        seeded("Probe standard signal-less transfer")
    }

    /// Under the midway scenario the robot's device moves a payload that the port goes on
    /// reading where it was; put in front of the port to finish it, it faces the port's own.
    #[test]
    fn a_payload_that_stops_part_way_leaves_the_port_reading_as_before() {
        for direction in [TransferDirection::Receive, TransferDirection::Deliver] {
            let before = direction == TransferDirection::Receive;
            let equipment = SimulatedEquipment::new(Scenario::Midway);
            let mut sensor = equipment.payload_sensor("scan");
            sensor.connect(Duration::ZERO).unwrap();
            let peer = equipment.transfer_peer();
            let work = step("A1", transfer_body(), Some(direction));
            equipment.set_up(&work).unwrap();
            let faced = (peer.port)().unwrap().material;
            assert_eq!(faced.swap(!before, Ordering::AcqRel), before);
            sensor.read().unwrap();
            assert_eq!(sensor.payload(), Some(before), "{direction:?}: part way");
            assert_eq!(
                (peer.port)().unwrap().material.load(Ordering::Acquire),
                !before,
                "the device moved it once"
            );

            let finish = EquipmentStep {
                midway: true,
                already_docked: false,
                ..work
            };
            equipment.set_up(&finish).unwrap();
            (peer.port)()
                .unwrap()
                .material
                .store(!before, Ordering::Release);
            sensor.read().unwrap();
            assert_eq!(
                sensor.payload(),
                Some(!before),
                "{direction:?}: the port's own"
            );
        }
    }

    /// A payload that stopped part way reads wherever a person puts it, on both sides.
    #[test]
    fn a_payload_moved_by_hand_reads_where_it_was_put() {
        let equipment = SimulatedEquipment::new(Scenario::Midway);
        assert!(equipment.move_payload(MovedTo::Port).is_err(), "no port");
        let mut sensor = equipment.payload_sensor("scan");
        sensor.connect(Duration::ZERO).unwrap();
        let peer = equipment.transfer_peer();
        let pick = step("A1", transfer_body(), Some(TransferDirection::Receive));
        for (to, aboard, on_port) in [
            (MovedTo::Robot, true, false),
            (MovedTo::Port, false, true),
            (MovedTo::Away, false, false),
        ] {
            equipment.set_up(&pick).unwrap();
            (peer.port)()
                .unwrap()
                .material
                .store(false, Ordering::Release);
            peer.carried.store(true, Ordering::Release);

            equipment.move_payload(to).unwrap();

            sensor.read().unwrap();
            assert_eq!(sensor.payload(), Some(on_port), "{to:?}: the port");
            assert_eq!(peer.carried.load(Ordering::Acquire), aboard, "{to:?}");
            assert_eq!(
                (peer.port)().unwrap().material.load(Ordering::Acquire),
                on_port,
                "{to:?}: the robot's device moves it from there"
            );
            let label = lock(&equipment.station).label.is_some();
            assert_eq!(label, to != MovedTo::Away, "{to:?}: what a reader finds");
        }
        equipment.set_up(&step("C1", charger_body(), None)).unwrap();
        assert!(equipment.move_payload(MovedTo::Port).is_err(), "a charger");
    }

    /// A port behaves as it was told to, for every robot, until it is told no more.
    #[test]
    fn a_port_behaves_as_a_simulation_says_until_it_is_mended() {
        let ports = Arc::new(PortScenarios::default());
        let equipment = SimulatedEquipment::new(Scenario::Normal).with_ports(Arc::clone(&ports));
        let part_way = |port: &str| {
            let pick = step(port, transfer_body(), Some(TransferDirection::Receive));
            equipment.set_up(&pick).unwrap();
            lock(&equipment.station).part_way.is_some()
        };
        assert!(ports.put("A1", "sideways").is_err());
        assert!(!part_way("A1"));
        ports.put("A1", "midway").unwrap();
        assert_eq!(ports.standing(), [("A1".into(), "midway".into())]);
        assert!(part_way("A1"));
        assert!(!part_way("A2"), "another port");
        ports.clear("A1");
        assert!(!part_way("A1"));
    }

    #[test]
    fn a_payload_sensor_reads_whether_the_port_the_robot_faces_holds_a_payload() {
        let equipment = SimulatedEquipment::new(Scenario::Normal);
        let mut sensor = equipment.payload_sensor("scan");
        assert!(sensor.read().is_err(), "not connected");
        sensor.connect(Duration::ZERO).unwrap();
        sensor.read().unwrap();
        assert_eq!(sensor.payload(), None, "no port in front of it");

        let pick = step("A1", transfer_body(), Some(TransferDirection::Receive));
        equipment.set_up(&pick).unwrap();
        sensor.read().unwrap();
        assert_eq!(
            sensor.payload(),
            Some(true),
            "a pick's port holds its payload"
        );

        let deliver = step("A2", transfer_body(), Some(TransferDirection::Deliver));
        equipment.set_up(&deliver).unwrap();
        sensor.read().unwrap();
        assert_eq!(sensor.payload(), Some(false), "a drop's port is free");

        let rack = step("R1", signal_less_body(), Some(TransferDirection::Receive));
        let rack = EquipmentStep {
            protocol: rack
                .protocol
                .map(|p| PinnedProtocol::new(p.id, p.version, "NONE".into(), false, p.body)),
            comm_id: None,
            ..rack
        };
        equipment.set_up(&rack).unwrap();
        sensor.read().unwrap();
        assert_eq!(
            sensor.payload(),
            Some(true),
            "a rack that trades no signals holds its payload all the same"
        );

        for (direction, found) in [
            (TransferDirection::Receive, false),
            (TransferDirection::Deliver, true),
        ] {
            equipment
                .set_up_as(
                    &step("A3", transfer_body(), Some(direction)),
                    Scenario::Misplaced,
                )
                .unwrap();
            sensor.read().unwrap();
            assert_eq!(
                sensor.payload(),
                Some(found),
                "{direction:?}: a misplaced payload is not where the task expects it"
            );
        }
        equipment.set_up(&rack).unwrap();
        sensor.read().unwrap();

        let held = equipment.station.lock().unwrap();
        sensor.read().unwrap();
        assert_eq!(
            sensor.payload(),
            Some(true),
            "kept while a set-up holds the station"
        );
        drop(held);
    }
}
