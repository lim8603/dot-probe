//! Layer 1 behavioral port: Identification.
//!
//! Answers the system-level question **"what entity was identified?"**
//!
//! Sources: barcode scanners, QR readers, RFID antennas, NFC readers.
//!
//! Consumers: fleet management ("identify this pallet"), MES integration,
//! location tagging.

use super::types::{EntityId, IdentificationCapability, ReadState};
use crate::device_info::DeviceInfo;

/// Layer 1 behavioral port for entity identification.
///
/// # Contract
///
/// - A reader reads when it is asked to. `start_read()` begins one read, which
///   goes on over the driver's cycles until it finds a label or tag or gives up;
///   `read_state()` tells which, from the moment `start_read()` returns.
/// - `latest_id()` returns what the last read found, or `None` while it is under
///   way, when it found nothing, and before the first one.
/// - A reader may never finish a read, as one whose trigger was lost: whoever
///   asks sets the time it waits.
///
/// # Capability gating
///
/// | Capability | Gates |
/// |------------|-------|
/// | `BARCODE` | Barcode reads reported |
/// | `QR_CODE` | QR code reads reported |
/// | `RFID` | RFID tag reads reported |
/// | `NFC` | NFC tag reads reported |
pub trait IdentificationPort: DeviceInfo {
    /// Returns the capability flags declared by this driver.
    fn capabilities(&self) -> IdentificationCapability;

    /// Begins one read for a label or tag of `sources`, in place of any under
    /// way. Sources the device cannot read are left out.
    fn start_read(&mut self, sources: IdentificationCapability);

    /// How the read begun last stands.
    fn read_state(&self) -> ReadState;

    /// Returns what the last read found, or `None` if it found nothing or is
    /// still under way.
    fn latest_id(&self) -> Option<&EntityId>;
}
