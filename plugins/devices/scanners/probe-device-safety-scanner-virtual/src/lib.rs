//! `VirtualSafetyScanner` — behavioural virtual [`ProtectiveStopPort`].
//!
//! Models a safety scanner (or the safety controller in front of several) that
//! switches field sets the way the device does: a requested set is sent on the
//! driver's `write` and the device reports it active from then on, or, with a
//! simulated world, once the world has judged its fields in it, so a report never
//! pairs one set with another set's fields. It lets a virtual robot run the real
//! field-set selection and speed limits end to end.
//! See ADR-079.
//!
//! Its fields see what the simulated world puts in them through a [`ScannerWorld`]:
//! another body in the protective or a warning field of the active set, and a body
//! touching its own, which a bumper wired to the safety controller reports as the
//! hardware protective zone. The world draws the fields and judges them; this
//! device only reports. Apart from that, a [`ScannerCause`] presses the E-Stop input
//! or has a field report a breach with nothing in it, as a faulty sensor does. Its
//! [`LinkCause`] makes it go silent or drop off. See ADR-101.
//!
//! It tests itself as it connects and reports the result, passed unless built with
//! [`VirtualSafetyScanner::failing_self_test`] or, never reporting one,
//! [`VirtualSafetyScanner::silent_self_test`], so a virtual robot goes through the
//! start-up check a real one does. See ADR-090.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU64, Ordering};

use probe_device::protective_stop::{
    ProtectiveStopCapability, ProtectiveStopPort, SafetyZone, SelfTest,
};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

/// A field a [`ScannerCause`] reports breached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The software protective field: the robot stops at once and moves on once it
    /// clears.
    Protective,
    /// The nearest warning field: the robot slows.
    Warning,
}

const ESTOP: u8 = 1;
const PROTECTIVE: u8 = 1 << 1;
const WARNING: u8 = 1 << 2;

/// What a simulation does to a [`VirtualSafetyScanner`] from outside its device
/// thread. The scanner reads it each cycle, as the device samples its inputs. A
/// clone acts on the same scanner.
#[derive(Debug, Clone, Default)]
pub struct ScannerCause(Arc<AtomicU8>);

impl ScannerCause {
    /// Presses the E-Stop input wired to the scanner, or lets it go.
    pub fn press_estop(&self, pressed: bool) {
        self.put(ESTOP, pressed);
    }

    /// Has `field` report a breach with nothing in it, or stop doing so.
    pub fn breach(&self, field: Field, breached: bool) {
        self.put(
            match field {
                Field::Protective => PROTECTIVE,
                Field::Warning => WARNING,
            },
            breached,
        );
    }

    fn put(&self, bit: u8, on: bool) {
        if on {
            self.0.fetch_or(bit, Ordering::AcqRel);
        } else {
            self.0.fetch_and(!bit, Ordering::AcqRel);
        }
    }

    fn bits(&self) -> u8 {
        self.0.load(Ordering::Acquire)
    }
}

const SEES_PROTECTIVE: u32 = 1;
const SEES_CONTACT: u32 = 1 << 1;
const WARNINGS_SHIFT: u32 = 16;
/// Where, in the world's word, the set its fields were judged in sits (plus one, 0 for
/// none), and the bit that says the world has judged at all.
const JUDGED_SHIFT: u32 = 32;
const JUDGED: u64 = 1 << 48;

/// What the simulated world sees in a [`VirtualSafetyScanner`]'s fields, and the
/// set the scanner has active for the world to draw them by. The world writes it
/// each of its cycles and the scanner reads it each of its own. Kept apart from
/// [`ScannerCause`], so lifting a cause never clears what the world sees, nor the
/// other way round. A clone acts on the same scanner.
#[derive(Debug, Clone, Default)]
pub struct ScannerWorld(Arc<WorldShared>);

#[derive(Debug, Default)]
struct WorldShared {
    /// What the world saw and the set it drew the fields of, in one word so a
    /// reader never pairs one cycle's sightings with another cycle's set.
    seen: AtomicU64,
    /// The active set plus one; 0 while none is.
    active: AtomicU16,
    /// The set the scanner last reported active to its robot plus one; 0 for none.
    /// Read by the world's diagnostics alone: it never changes what the world sees.
    reported: AtomicU16,
}

impl ScannerWorld {
    /// What the world sees now in the fields of `set`, the set it drew them by: a
    /// body in the protective field, the warning fields a body is in (bit 0 = the
    /// nearest), and a body touching the robot's own.
    pub fn see(&self, set: Option<u8>, protective: bool, warnings: u16, contact: bool) {
        let mut seen = u32::from(warnings) << WARNINGS_SHIFT;
        if protective {
            seen |= SEES_PROTECTIVE;
        }
        if contact {
            seen |= SEES_CONTACT;
        }
        let set = set.map_or(0, |set| u64::from(set) + 1);
        self.0.seen.store(
            u64::from(seen) | set << JUDGED_SHIFT | JUDGED,
            Ordering::Release,
        );
    }

    /// The set the scanner reports active, as its last write left it.
    #[must_use]
    pub fn active_set(&self) -> Option<u8> {
        match self.0.active.load(Ordering::Acquire) {
            0 => None,
            plus_one => u8::try_from(plus_one - 1).ok(),
        }
    }

    /// The set the scanner last reported active to its robot, as of its last read:
    /// the set the world last judged in once it has judged, else the one written.
    #[must_use]
    pub fn reported_set(&self) -> Option<u8> {
        match self.0.reported.load(Ordering::Acquire) {
            0 => None,
            plus_one => u8::try_from(plus_one - 1).ok(),
        }
    }

    fn publish(&self, active: Option<u8>) {
        let plus_one = active.map_or(0, |set| u16::from(set) + 1);
        self.0.active.store(plus_one, Ordering::Release);
    }

    fn report(&self, reported: Option<u8>) {
        let plus_one = reported.map_or(0, |set| u16::from(set) + 1);
        self.0.reported.store(plus_one, Ordering::Release);
    }

    /// What the world last saw, with the set it judged in.
    fn seen(&self) -> (u32, Drawn) {
        let word = self.0.seen.load(Ordering::Acquire);
        // The low half is the sightings as `see` packed them.
        #[expect(clippy::cast_possible_truncation, reason = "the low 32 bits")]
        let seen = word as u32;
        let drawn = if word & JUDGED == 0 {
            Drawn::Unjudged
        } else {
            Drawn::In(match (word >> JUDGED_SHIFT) & 0xFFFF {
                0 => None,
                plus_one => u8::try_from(plus_one - 1).ok(),
            })
        };
        (seen, drawn)
    }
}

/// The set a world drew a scanner's fields by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drawn {
    /// No world has judged: the set last written stands.
    Unjudged,
    /// The world judged the fields of this set, `None` for no set.
    In(Option<u8>),
}

/// Behavioural virtual safety scanner.
#[derive(Debug)]
pub struct VirtualSafetyScanner {
    id: String,
    capabilities: ProtectiveStopCapability,
    /// The set asked for, sent on the next write.
    requested: Option<u8>,
    /// The set the device reports active.
    active: Option<u8>,
    connected: bool,
    /// What its self test finds once it connects.
    finds: SelfTest,
    cause: ScannerCause,
    /// The cause as the last cycle read it.
    sampled: u8,
    world: ScannerWorld,
    /// What the world saw as the last cycle read it.
    sampled_world: u32,
    /// The set the world drew those fields by. A switched set is reported active once
    /// the world has judged in it, as a device reports its fields with the set that
    /// drew them.
    sampled_set: Drawn,
    link: LinkCause,
}

impl VirtualSafetyScanner {
    /// A scanner with switchable field sets; with `speed_monitoring` it also declares
    /// the safety controller's speed monitoring, which never trips.
    #[must_use]
    pub fn new(id: impl Into<String>, speed_monitoring: bool) -> Self {
        let mut capabilities = ProtectiveStopCapability::E_STOP
            | ProtectiveStopCapability::ZONE_MONITORING
            | ProtectiveStopCapability::FIELD_SETS
            | ProtectiveStopCapability::SELF_TEST;
        if speed_monitoring {
            capabilities = capabilities | ProtectiveStopCapability::SPEED_MONITORING;
        }
        Self {
            id: id.into(),
            capabilities,
            requested: None,
            active: None,
            connected: false,
            finds: SelfTest::Passed,
            cause: ScannerCause::default(),
            sampled: 0,
            world: ScannerWorld::default(),
            sampled_world: 0,
            sampled_set: Drawn::Unjudged,
            link: LinkCause::default(),
        }
    }

    /// A scanner whose fields see what `world` puts in them.
    #[must_use]
    pub fn with_world(mut self, world: ScannerWorld) -> Self {
        self.world = world;
        self
    }

    /// A scanner that reads `cause` each cycle.
    #[must_use]
    pub fn with_cause(mut self, cause: ScannerCause) -> Self {
        self.cause = cause;
        self
    }

    /// A scanner whose link is `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }

    fn sampled(&self, bit: u8) -> bool {
        self.sampled & bit != 0
    }

    /// A scanner whose self test fails, as a device unfit to guard the robot reports.
    #[must_use]
    pub fn failing_self_test(mut self) -> Self {
        self.finds = SelfTest::Failed;
        self
    }

    /// A scanner that answers but never reports its self test's result, as a device
    /// whose test hangs does.
    #[must_use]
    pub fn silent_self_test(mut self) -> Self {
        self.finds = SelfTest::NotReported;
        self
    }
}

impl DeviceInfo for VirtualSafetyScanner {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        25.0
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

impl DeviceDriver for VirtualSafetyScanner {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.sampled = self.cause.bits();
        (self.sampled_world, self.sampled_set) = self.world.seen();
        self.world.report(self.active_field_set());
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        if self.requested.is_some() {
            self.active = self.requested;
        }
        self.world.publish(self.active);
        Ok(())
    }
}

impl Connectable for VirtualSafetyScanner {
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
    /// A restarted device has no set active until it is sent one again.
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.requested = None;
        self.active = None;
        self.sampled = 0;
        self.sampled_world = 0;
        self.sampled_set = Drawn::Unjudged;
        self.world.publish(None);
        self.world.report(None);
        Ok(())
    }
}

impl ProtectiveStopPort for VirtualSafetyScanner {
    fn capabilities(&self) -> ProtectiveStopCapability {
        self.capabilities
    }
    fn emergency_stop_active(&self) -> bool {
        self.sampled(ESTOP)
    }
    fn is_zone_violated(&self, zone: SafetyZone) -> bool {
        match zone {
            SafetyZone::HardwareProtective => self.sampled_world & SEES_CONTACT != 0,
            SafetyZone::SoftwareProtective => {
                self.sampled(PROTECTIVE) || self.sampled_world & SEES_PROTECTIVE != 0
            }
            SafetyZone::Warning => self.warning_fields_violated() != 0,
            SafetyZone::Custom(_) => false,
        }
    }
    fn warning_fields_violated(&self) -> u16 {
        let seen = u16::try_from(self.sampled_world >> WARNINGS_SHIFT).unwrap_or(u16::MAX);
        u16::from(self.sampled(WARNING)) | seen
    }
    fn active_field_set(&self) -> Option<u8> {
        match self.sampled_set {
            Drawn::In(set) => set,
            Drawn::Unjudged => self.active,
        }
    }
    fn select_field_set(&mut self, set: u8) {
        self.requested = Some(set);
    }
    /// Nothing before it first connects.
    fn self_test(&self) -> SelfTest {
        if self.connected {
            self.finds
        } else {
            SelfTest::NotReported
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected_scanner() -> VirtualSafetyScanner {
        let mut s = VirtualSafetyScanner::new("scan-v", false);
        s.connect(Duration::from_millis(1)).unwrap();
        s
    }

    #[test]
    fn a_requested_set_is_active_after_the_next_write() {
        let mut s = connected_scanner();
        assert_eq!(s.active_field_set(), None);
        s.select_field_set(3);
        assert_eq!(s.active_field_set(), None, "not sent yet");
        s.read().unwrap();
        s.write().unwrap();
        assert_eq!(s.active_field_set(), Some(3));
        s.select_field_set(1);
        s.write().unwrap();
        assert_eq!(s.active_field_set(), Some(1));
    }

    #[test]
    fn a_reset_device_forgets_its_set() {
        let mut s = connected_scanner();
        s.select_field_set(2);
        s.write().unwrap();
        s.reset().unwrap();
        s.connect(Duration::from_millis(1)).unwrap();
        s.write().unwrap();
        assert_eq!(s.active_field_set(), None);
    }

    #[test]
    fn its_fields_stay_clear() {
        let s = connected_scanner();
        assert!(!s.emergency_stop_active());
        assert!(!s.is_zone_violated(SafetyZone::HardwareProtective));
        assert!(!s.is_zone_violated(SafetyZone::SoftwareProtective));
        assert_eq!(s.warning_fields_violated(), 0);
        assert!(!s.speed_monitor_tripped());
    }

    #[test]
    fn speed_monitoring_is_declared_only_when_asked() {
        let field_sets = VirtualSafetyScanner::new("a", false).capabilities();
        assert!(field_sets.contains(ProtectiveStopCapability::FIELD_SETS));
        assert!(!field_sets.contains(ProtectiveStopCapability::SPEED_MONITORING));
        let controller = VirtualSafetyScanner::new("b", true).capabilities();
        assert!(controller.contains(ProtectiveStopCapability::SPEED_MONITORING));
    }

    #[test]
    fn it_reports_its_self_test_once_connected() {
        let s = VirtualSafetyScanner::new("scan-v", false);
        assert!(
            s.capabilities()
                .contains(ProtectiveStopCapability::SELF_TEST)
        );
        assert_eq!(s.self_test(), SelfTest::NotReported);
        assert_eq!(connected_scanner().self_test(), SelfTest::Passed);
        let mut silent = VirtualSafetyScanner::new("scan-v", false).silent_self_test();
        silent.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(silent.self_test(), SelfTest::NotReported, "never a result");
        let mut failing = VirtualSafetyScanner::new("scan-v", false).failing_self_test();
        failing.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(failing.self_test(), SelfTest::Failed);
    }

    #[test]
    fn a_cause_shows_from_the_next_read_until_it_is_lifted() {
        let cause = ScannerCause::default();
        let mut s = connected_scanner().with_cause(cause.clone());
        cause.press_estop(true);
        cause.breach(Field::Protective, true);
        assert!(!s.emergency_stop_active(), "not read yet");
        s.read().unwrap();
        assert!(s.emergency_stop_active());
        assert!(s.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(!s.is_zone_violated(SafetyZone::HardwareProtective));
        assert_eq!(s.warning_fields_violated(), 0);

        cause.press_estop(false);
        cause.breach(Field::Protective, false);
        cause.breach(Field::Warning, true);
        s.read().unwrap();
        assert!(!s.emergency_stop_active());
        assert!(!s.is_zone_violated(SafetyZone::SoftwareProtective));
        assert_eq!(s.warning_fields_violated(), 1, "the nearest warning field");

        cause.breach(Field::Warning, false);
        s.read().unwrap();
        assert_eq!(s.warning_fields_violated(), 0);
    }

    #[test]
    fn a_lost_link_drops_the_scanner_until_it_is_back() {
        let link = LinkCause::default();
        let mut s = connected_scanner().with_link(link.clone());
        link.set(probe_device_link_virtual::LinkState::Disconnected);
        assert_eq!(s.read().unwrap_err(), DeviceError::NotConnected);
        assert!(!s.is_connected());
        assert!(s.connect(Duration::from_millis(1)).is_err());
        link.set(probe_device_link_virtual::LinkState::Up);
        s.connect(Duration::from_millis(1)).unwrap();
        s.read().unwrap();
    }

    #[test]
    fn what_the_world_sees_shows_from_the_next_read_apart_from_any_cause() {
        let (cause, world) = (ScannerCause::default(), ScannerWorld::default());
        let mut s = connected_scanner()
            .with_cause(cause.clone())
            .with_world(world.clone());
        world.see(None, true, 0b10, false);
        assert!(
            !s.is_zone_violated(SafetyZone::SoftwareProtective),
            "not read yet"
        );
        s.read().unwrap();
        assert!(s.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(s.is_zone_violated(SafetyZone::Warning));
        assert_eq!(
            s.warning_fields_violated(),
            0b10,
            "the second warning field"
        );
        assert!(!s.is_zone_violated(SafetyZone::HardwareProtective));

        cause.breach(Field::Warning, true);
        world.see(None, false, 0, true);
        s.read().unwrap();
        assert!(!s.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(
            s.is_zone_violated(SafetyZone::HardwareProtective),
            "a body touching"
        );
        assert_eq!(s.warning_fields_violated(), 1, "the cause stays");

        cause.breach(Field::Warning, false);
        world.see(None, false, 0b1, false);
        s.read().unwrap();
        assert_eq!(
            s.warning_fields_violated(),
            1,
            "lifting the cause leaves the world's"
        );
        assert!(!s.is_zone_violated(SafetyZone::HardwareProtective));
    }

    #[test]
    fn the_world_reads_the_set_the_scanner_reports_active() {
        let world = ScannerWorld::default();
        let mut s = connected_scanner().with_world(world.clone());
        assert_eq!(world.active_set(), None);
        s.select_field_set(0);
        s.write().unwrap();
        assert_eq!(world.active_set(), Some(0));
        s.select_field_set(255);
        s.write().unwrap();
        assert_eq!(world.active_set(), Some(255));
        s.reset().unwrap();
        assert_eq!(world.active_set(), None);
    }

    /// A switched set is reported active once the world has judged its fields in it,
    /// never beside the fields of the set before.
    #[test]
    fn a_set_is_reported_with_the_fields_it_drew() {
        let world = ScannerWorld::default();
        let mut s = connected_scanner().with_world(world.clone());
        s.select_field_set(1);
        s.write().unwrap();
        world.see(Some(1), false, 0b1, false);
        s.read().unwrap();
        assert_eq!(s.active_field_set(), Some(1));
        assert_eq!(s.warning_fields_violated(), 0b1);

        s.select_field_set(4);
        s.write().unwrap();
        assert_eq!(
            world.active_set(),
            Some(4),
            "the world draws the new set next"
        );
        s.read().unwrap();
        assert_eq!(
            s.active_field_set(),
            Some(1),
            "its fields are still the old set's"
        );
        assert_eq!(s.warning_fields_violated(), 0b1);
        assert_eq!(
            world.reported_set(),
            Some(1),
            "the world reads what it reports"
        );

        world.see(Some(4), false, 0, false);
        s.read().unwrap();
        assert_eq!(s.active_field_set(), Some(4));
        assert_eq!(s.warning_fields_violated(), 0);
        assert_eq!(world.reported_set(), Some(4));
        s.reset().unwrap();
        assert_eq!(world.reported_set(), None, "a reset device reports none");
    }

    #[test]
    fn a_disconnected_scanner_fails_its_cycle() {
        let mut s = VirtualSafetyScanner::new("scan-v", false);
        assert_eq!(s.read().unwrap_err(), DeviceError::NotConnected);
        assert_eq!(s.write().unwrap_err(), DeviceError::NotConnected);
    }
}
