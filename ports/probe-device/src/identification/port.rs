//! Layer 1 behavioral port: Identification.
//!
//! Answers the system-level question **"what entity was identified?"**
//!
//! Sources: barcode scanners, QR readers, RFID antennas, NFC readers.
//!
//! Consumers: fleet management ("identify this pallet"), MES integration,
//! location tagging.

use super::types::{EntityId, IdentificationCapability};
use crate::device_info::DeviceInfo;

/// Layer 1 behavioral port for entity identification.
///
/// # Contract
///
/// - `latest_id()` returns the most recently identified entity, or `None`
///   if nothing has been read since the last clear/power-on.
/// - The driver updates the internal entity when a new read succeeds.
///   Consecutive calls return the same reference until a new read occurs.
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

    /// Returns the most recently identified entity, or `None` if no
    /// entity has been read.
    fn latest_id(&self) -> Option<&EntityId>;
}
