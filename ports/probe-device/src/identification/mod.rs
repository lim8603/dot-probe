//! Identification port — Layer 1 behavioral contract.
//!
//! Answers the system-level question **"what entity was identified?"**
//!
//! Sources: barcode scanners, QR readers, RFID antennas, NFC readers.
//!
//! See [`IdentificationPort`] for the trait contract and
//! [`StubIdentification`] for the test stub.

pub mod port;
pub mod stub;
pub mod types;

pub use port::IdentificationPort;
pub use stub::{StubIdentification, StubIdentificationNone};
pub use types::{EntityId, IdSource, IdentificationCapability, ReadState};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::types::SensorStatus;

    // ── IdSource ───────────────────────────────────────────

    #[test]
    fn id_source_display() {
        assert_eq!(IdSource::Barcode.to_string(), "Barcode");
        assert_eq!(IdSource::QrCode.to_string(), "QrCode");
        assert_eq!(IdSource::Rfid.to_string(), "Rfid");
        assert_eq!(IdSource::Nfc.to_string(), "Nfc");
        assert_eq!(IdSource::Custom(7).to_string(), "Custom(7)");
    }

    // ── IdentificationCapability ───────────────────────────

    #[test]
    fn capability_empty_and_all() {
        let empty = IdentificationCapability::empty();
        assert_eq!(empty.bits(), 0);

        let all = IdentificationCapability::all();
        assert!(all.contains(IdentificationCapability::BARCODE));
        assert!(all.contains(IdentificationCapability::QR_CODE));
        assert!(all.contains(IdentificationCapability::RFID));
        assert!(all.contains(IdentificationCapability::NFC));
    }

    #[test]
    fn capability_bitor() {
        let caps = IdentificationCapability::BARCODE | IdentificationCapability::QR_CODE;
        assert!(caps.contains(IdentificationCapability::BARCODE));
        assert!(caps.contains(IdentificationCapability::QR_CODE));
        assert!(!caps.contains(IdentificationCapability::RFID));
    }

    #[test]
    fn capability_bitand() {
        let a = IdentificationCapability::BARCODE | IdentificationCapability::RFID;
        let b = IdentificationCapability::BARCODE | IdentificationCapability::QR_CODE;
        let intersection = a & b;
        assert!(intersection.contains(IdentificationCapability::BARCODE));
        assert!(!intersection.contains(IdentificationCapability::RFID));
    }

    #[test]
    fn capability_not() {
        let caps = IdentificationCapability::BARCODE;
        let inverted = !caps;
        assert!(!inverted.contains(IdentificationCapability::BARCODE));
        assert!(inverted.contains(IdentificationCapability::QR_CODE));
        assert!(inverted.contains(IdentificationCapability::RFID));
        assert!(inverted.contains(IdentificationCapability::NFC));
    }

    #[test]
    fn capability_sub() {
        let all = IdentificationCapability::all();
        let without = all - IdentificationCapability::NFC;
        assert!(without.contains(IdentificationCapability::BARCODE));
        assert!(!without.contains(IdentificationCapability::NFC));
    }

    #[test]
    fn capability_intersects() {
        let a = IdentificationCapability::BARCODE;
        let b = IdentificationCapability::BARCODE | IdentificationCapability::RFID;
        assert!(a.intersects(b));
        assert!(!a.intersects(IdentificationCapability::NFC));
    }

    // ── StubIdentification ─────────────────────────────────

    #[test]
    fn stub_initial_state() {
        let stub = StubIdentification::new("reader-1", IdentificationCapability::BARCODE);
        assert_eq!(stub.device_id(), "reader-1");
        assert!(stub.latest_id().is_none());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_set_entity_and_read() {
        let mut stub = StubIdentification::new(
            "reader-1",
            IdentificationCapability::BARCODE | IdentificationCapability::QR_CODE,
        );

        let entity = EntityId {
            value: "PALLET-0042".into(),
            source: IdSource::Barcode,
            timestamp_ms: 1000,
        };
        stub.set_entity(entity.clone());

        let read = stub.latest_id().unwrap();
        assert_eq!(read.value, "PALLET-0042");
        assert_eq!(read.source, IdSource::Barcode);
        assert_eq!(read.timestamp_ms, 1000);
    }

    #[test]
    fn stub_clear_drops_entity() {
        let mut stub = StubIdentification::new("reader-1", IdentificationCapability::RFID);

        stub.set_entity(EntityId {
            value: "TAG-001".into(),
            source: IdSource::Rfid,
            timestamp_ms: 500,
        });
        assert!(stub.latest_id().is_some());

        stub.clear();
        assert!(stub.latest_id().is_none());
    }

    #[test]
    fn stub_read_ends_as_the_test_says() {
        let mut stub = StubIdentification::new("reader-1", IdentificationCapability::RFID);
        assert_eq!(stub.read_state(), ReadState::Idle);

        stub.start_read(IdentificationCapability::all());
        assert_eq!(stub.read_state(), ReadState::Reading);
        assert_eq!(stub.asked(), Some(IdentificationCapability::RFID));
        let tag = EntityId {
            value: "TAG-001".into(),
            source: IdSource::Rfid,
            timestamp_ms: 500,
        };
        stub.finish(Some(tag.clone()));
        assert_eq!(stub.read_state(), ReadState::Done);
        assert_eq!(stub.latest_id(), Some(&tag));

        stub.start_read(IdentificationCapability::RFID);
        assert_eq!(stub.latest_id(), None, "what was read before is gone");
        stub.finish(None);
        assert_eq!(
            (stub.read_state(), stub.latest_id()),
            (ReadState::Done, None)
        );
    }

    #[test]
    fn stub_health_override() {
        let mut stub = StubIdentification::new("reader-1", IdentificationCapability::BARCODE);
        stub.set_health(crate::types::SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 200,
            error_count: 1,
        });
        assert_eq!(stub.health().status, SensorStatus::Error);
    }

    // ── StubIdentificationNone ─────────────────────────────

    #[test]
    fn stub_none_always_empty() {
        let stub = StubIdentificationNone::new("none");
        assert!(stub.latest_id().is_none());
        assert_eq!(stub.capabilities(), IdentificationCapability::empty());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    // ── Trait object safety ────────────────────────────────

    #[test]
    fn trait_object_dispatches() {
        let stub = StubIdentification::new("reader-1", IdentificationCapability::BARCODE);
        let port: Box<dyn IdentificationPort> = Box::new(stub);
        assert!(port.latest_id().is_none());
        assert_eq!(port.device_id(), "reader-1");
    }

    #[test]
    fn trait_upcast_to_device_info() {
        let stub = StubIdentification::new("reader-1", IdentificationCapability::BARCODE);
        let port: Box<dyn IdentificationPort> = Box::new(stub);
        let info: &dyn DeviceInfo = &*port;
        assert_eq!(info.device_id(), "reader-1");
    }
}
