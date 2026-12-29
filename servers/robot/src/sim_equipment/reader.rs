//! The reader of payload identifiers on a simulated robot.
//!
//! No payload of a simulation outlasts its task, so none carries a label of its own:
//! the reader reads the payload a pick took on by the port it came from,
//! `<equipment id>/<port>`. An order naming that identifier matches. It finds nothing
//! while the payload still stands at its port. A [`ReaderCause`] has it miss, or read
//! another identifier. See ADR-101 and ADR-115.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, EntityId, IdSource,
    IdentificationCapability, IdentificationPort, ReadState, SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

use super::{Facing, Station};

/// How long a read takes, whether or not it finds a label.
const READ_TIME: Duration = Duration::from_millis(200);

/// The reads a [`ReaderCause`] has find nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Misses {
    #[default]
    None,
    /// This many more.
    Next(u32),
    /// Every one until it is fixed.
    All,
}

/// What a simulation has a reader do wrong, shared between the reader and whatever
/// sets it.
#[derive(Debug, Clone, Default)]
pub struct ReaderCause(Arc<Mutex<Wrong>>);

#[derive(Debug, Default)]
struct Wrong {
    misses: Misses,
    /// The identifier read in place of the payload's own.
    other_id: Option<String>,
}

impl ReaderCause {
    /// Has the reader's next reads find nothing, as `misses` says.
    pub fn miss(&self, misses: Misses) {
        self.lock().misses = misses;
    }

    /// The reads yet to find nothing.
    #[must_use]
    pub fn misses(&self) -> Misses {
        self.lock().misses
    }

    /// Has every payload read as `id`; `None` as its own again.
    pub fn read_as(&self, id: Option<String>) {
        self.lock().other_id = id;
    }

    /// Takes one read of a payload labelled `own`: what it reads as, `None` for a miss.
    fn take_read(&self, own: String) -> Option<String> {
        let mut wrong = self.lock();
        match wrong.misses {
            Misses::All => return None,
            Misses::Next(left) if left > 0 => {
                wrong.misses = match left - 1 {
                    0 => Misses::None,
                    left => Misses::Next(left),
                };
                return None;
            }
            Misses::None | Misses::Next(_) => {}
        }
        Some(wrong.other_id.clone().unwrap_or(own))
    }

    fn lock(&self) -> MutexGuard<'_, Wrong> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A virtual reader of payload identifiers. See the module documentation.
#[derive(Debug)]
pub struct VirtualIdentifierReader {
    id: String,
    station: Arc<Mutex<Station>>,
    capabilities: IdentificationCapability,
    connected: bool,
    link: LinkCause,
    cause: ReaderCause,
    state: ReadState,
    /// What the read under way looks for, and when it began.
    asked: (IdentificationCapability, Instant),
    entity: Option<EntityId>,
}

impl VirtualIdentifierReader {
    /// A reader `id` that can read `capabilities`, of the payloads taken on at
    /// `station`.
    pub(super) fn new(
        id: String,
        station: Arc<Mutex<Station>>,
        capabilities: IdentificationCapability,
    ) -> Self {
        Self {
            id,
            station,
            capabilities,
            connected: false,
            link: LinkCause::default(),
            cause: ReaderCause::default(),
            state: ReadState::Idle,
            asked: (IdentificationCapability::empty(), Instant::now()),
            entity: None,
        }
    }

    /// The reader with its link `link` and what goes wrong with it `cause`.
    #[must_use]
    pub fn with_causes(mut self, link: LinkCause, cause: ReaderCause) -> Self {
        self.link = link;
        self.cause = cause;
        self
    }

    /// Ends the read under way once its time is up. A set-up holding the station keeps
    /// it under way a cycle more.
    fn go_on(&mut self) {
        let (sources, began) = self.asked;
        if self.state != ReadState::Reading || began.elapsed() < READ_TIME {
            return;
        }
        let Ok(station) = self.station.try_lock() else {
            return;
        };
        // Off its port, the payload is on the robot, in the reader's sight.
        let aboard = station
            .facing
            .as_ref()
            .and_then(Facing::material)
            .is_some_and(|material| !material.load(Ordering::Acquire));
        let label = station.label.clone().filter(|_| aboard);
        drop(station);
        self.state = ReadState::Done;
        self.entity = label
            .zip(source_among(sources))
            .and_then(|(own, source)| Some((self.cause.take_read(own)?, source)))
            .map(|(value, source)| EntityId {
                value,
                source,
                timestamp_ms: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |at| u64::try_from(at.as_millis()).unwrap_or(u64::MAX)),
            });
    }
}

/// The first of `sources`: the label every simulated payload is taken to carry.
fn source_among(sources: IdentificationCapability) -> Option<IdSource> {
    [
        (IdentificationCapability::BARCODE, IdSource::Barcode),
        (IdentificationCapability::QR_CODE, IdSource::QrCode),
        (IdentificationCapability::RFID, IdSource::Rfid),
        (IdentificationCapability::NFC, IdSource::Nfc),
    ]
    .into_iter()
    .find(|(capability, _)| sources.contains(*capability))
    .map(|(_, source)| source)
}

/// The label of the payload at `port` of `equipment_id`.
pub(super) fn label_of(equipment_id: &str, port: &str) -> String {
    format!("{equipment_id}/{port}")
}

impl DeviceInfo for VirtualIdentifierReader {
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

impl DeviceDriver for VirtualIdentifierReader {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.go_on();
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualIdentifierReader {
    fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
        self.link.connect()?;
        self.connected = true;
        Ok(())
    }
    fn disconnect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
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

impl IdentificationPort for VirtualIdentifierReader {
    fn capabilities(&self) -> IdentificationCapability {
        self.capabilities
    }

    fn start_read(&mut self, sources: IdentificationCapability) {
        self.asked = (sources & self.capabilities, Instant::now());
        self.entity = None;
        self.state = ReadState::Reading;
    }

    fn read_state(&self) -> ReadState {
        self.state
    }

    fn latest_id(&self) -> Option<&EntityId> {
        self.entity.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use probe_fleet_interface::equipment::{EquipmentStep, TransferDirection};
    use probe_handshake::Scenario;
    use probe_world::protocol::PinnedProtocol;

    use super::super::SimulatedEquipment;
    use super::*;

    fn step(direction: TransferDirection) -> EquipmentStep {
        let body = probe_world::protocol::seeded_body(
            probe_world::seeded::SOLUTION_MIGRATIONS,
            "Probe standard transfer IR",
        )
        .unwrap();
        EquipmentStep {
            slot: None,
            midway: false,
            already_docked: false,
            equipment_id: "stocker-1".into(),
            port: "A1".into(),
            contact_node: "N1".into(),
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: Some(direction),
            protocol: Some(PinnedProtocol::new(
                "p-1".into(),
                1,
                "RF".into(),
                false,
                body,
            )),
            comm_id: Some("STK01A".into()),
            retries: 0,
        }
    }

    /// Reads once with `reader`, over its device thread's cycles.
    fn read_once(reader: &mut VirtualIdentifierReader) -> Option<EntityId> {
        reader.start_read(IdentificationCapability::all());
        reader.read().unwrap();
        assert_eq!(reader.read_state(), ReadState::Reading, "a read takes time");
        std::thread::sleep(READ_TIME);
        reader.read().unwrap();
        assert_eq!(reader.read_state(), ReadState::Done);
        reader.latest_id().cloned()
    }

    #[test]
    fn a_payload_reads_as_its_port_once_it_is_off_it_and_as_the_cause_says() {
        let equipment = SimulatedEquipment::new(Scenario::Normal);
        let cause = ReaderCause::default();
        let mut reader = equipment
            .identifier_reader("reader", IdentificationCapability::RFID)
            .with_causes(LinkCause::default(), cause.clone());
        assert!(reader.read().is_err(), "not connected");
        reader.connect(Duration::ZERO).unwrap();
        assert_eq!(read_once(&mut reader), None, "no payload anywhere");

        equipment.set_up(&step(TransferDirection::Receive)).unwrap();
        assert_eq!(read_once(&mut reader), None, "it stands at its port still");
        let port = (equipment.transfer_peer().port)().unwrap();
        port.material.store(false, Ordering::Release);
        let found = read_once(&mut reader).unwrap();
        assert_eq!(
            (found.value.as_str(), found.source),
            ("stocker-1/A1", IdSource::Rfid)
        );

        cause.read_as(Some("C-9".into()));
        cause.miss(Misses::Next(1));
        assert_eq!(read_once(&mut reader), None);
        assert_eq!(cause.misses(), Misses::None, "spent");
        assert_eq!(read_once(&mut reader).unwrap().value, "C-9");
        cause.miss(Misses::All);
        assert_eq!(read_once(&mut reader), None);
        assert_eq!(cause.misses(), Misses::All);

        cause.miss(Misses::None);
        cause.read_as(None);
        equipment.set_up(&step(TransferDirection::Deliver)).unwrap();
        assert_eq!(read_once(&mut reader), None, "a drop takes nothing on");
    }
}
