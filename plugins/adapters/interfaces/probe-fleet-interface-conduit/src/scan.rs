//! The reading of payload identifiers in the conduit contract, both ways: the
//! fleet writes what a pick is to read into a dispatch and reads the reading off a
//! state frame; the robot reads the dispatch and writes the reading. See ADR-115.

use probe_fleet_interface::{ScanMoment, ScanReport, ScanRequest, ScanSource};
use uuid::Uuid;

use crate::{pb, said};

/// The wire form of what a pick is to read.
#[must_use]
pub fn scan_to_pb(scan: &ScanRequest) -> pb::ScanRequest {
    pb::ScanRequest {
        sources: scan
            .sources
            .iter()
            .map(|source| source_to_pb(Some(*source)).into())
            .collect(),
        tries: u32::from(scan.tries),
    }
}

/// A robot's reading of what a dispatch asks it to read. A kind of label it does
/// not know is left out.
#[must_use]
pub fn scan_from_pb(scan: &pb::ScanRequest) -> ScanRequest {
    ScanRequest {
        sources: scan
            .sources
            .iter()
            .filter_map(|source| source_from_pb(*source))
            .collect(),
        tries: u8::try_from(scan.tries).unwrap_or(u8::MAX),
    }
}

/// The wire form of a reading, as a robot reports it.
#[must_use]
pub fn scan_report_to_pb(report: &ScanReport) -> pb::ScanReport {
    pb::ScanReport {
        task_id: report.task_id.to_string(),
        attempt: report.attempt,
        slot: report.slot.clone().unwrap_or_default(),
        id: report.id.clone().unwrap_or_default(),
        source: source_to_pb(report.source).into(),
        tries: report.tries,
        moment: match report.moment {
            ScanMoment::BeforeLoading => pb::ScanMoment::BeforeLoading,
            ScanMoment::Seated => pb::ScanMoment::Seated,
        }
        .into(),
    }
}

/// The fleet's reading of a robot's report. A task id that does not parse names
/// nothing the fleet holds, so it maps to nothing.
pub(crate) fn scan_report_from_pb(report: &pb::ScanReport) -> Option<ScanReport> {
    Some(ScanReport {
        task_id: Uuid::parse_str(&report.task_id).ok()?,
        attempt: report.attempt,
        slot: said(&report.slot),
        id: said(&report.id),
        source: source_from_pb(report.source),
        tries: report.tries,
        moment: match pb::ScanMoment::try_from(report.moment) {
            Ok(pb::ScanMoment::BeforeLoading) => ScanMoment::BeforeLoading,
            Ok(pb::ScanMoment::Seated | pb::ScanMoment::Unspecified) | Err(_) => ScanMoment::Seated,
        },
    })
}

fn source_to_pb(source: Option<ScanSource>) -> pb::ScanSource {
    match source {
        Some(ScanSource::Qr) => pb::ScanSource::Qr,
        Some(ScanSource::Barcode) => pb::ScanSource::Barcode,
        Some(ScanSource::Rfid) => pb::ScanSource::Rfid,
        Some(ScanSource::Nfc) => pb::ScanSource::Nfc,
        _ => pb::ScanSource::Unspecified,
    }
}

fn source_from_pb(source: i32) -> Option<ScanSource> {
    match pb::ScanSource::try_from(source) {
        Ok(pb::ScanSource::Qr) => Some(ScanSource::Qr),
        Ok(pb::ScanSource::Barcode) => Some(ScanSource::Barcode),
        Ok(pb::ScanSource::Rfid) => Some(ScanSource::Rfid),
        Ok(pb::ScanSource::Nfc) => Some(ScanSource::Nfc),
        Ok(pb::ScanSource::Unspecified) | Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use probe_fleet_interface::{ScanMoment, ScanSource, TaskSpec};
    use prost::Message;
    use uuid::Uuid;

    use super::*;
    use crate::{from_pb_state, to_pb_dispatch};

    fn asked() -> ScanRequest {
        ScanRequest {
            sources: vec![ScanSource::Qr, ScanSource::Barcode],
            tries: 3,
        }
    }

    fn read(id: Option<&str>) -> ScanReport {
        ScanReport {
            task_id: Uuid::from_u128(5),
            attempt: 2,
            slot: Some("A1".to_owned()),
            id: id.map(str::to_owned),
            source: Some(ScanSource::Rfid),
            tries: 3,
            moment: ScanMoment::Seated,
        }
    }

    /// What the fleet asks is what the robot reads, through the bytes on the wire,
    /// and a dispatch that asks nothing says nothing.
    #[test]
    fn what_a_pick_is_to_read_survives_the_wire() {
        let mut pick = TaskSpec::new(Uuid::new_v4(), "pick");
        assert_eq!(to_pb_dispatch(&pick).scan, None);
        pick.scan = Some(asked());
        let wire = to_pb_dispatch(&pick).encode_to_vec();
        let read = pb::DispatchRequest::decode(wire.as_slice()).unwrap().scan;
        assert_eq!(read.as_ref().map(scan_from_pb), Some(asked()));
    }

    /// A reading comes through a state frame whole; an id that was not read, a
    /// frame with none and a report of no task read as what they are.
    #[test]
    fn a_reading_survives_a_state_frame() {
        let frame = |last_scan| {
            let frame = pb::RobotState {
                last_scan,
                ..Default::default()
            };
            let wire = frame.encode_to_vec();
            from_pb_state(&pb::RobotState::decode(wire.as_slice()).unwrap()).last_scan
        };
        for report in [read(Some("C-1")), read(None)] {
            assert_eq!(frame(Some(scan_report_to_pb(&report))), Some(report));
        }
        assert_eq!(frame(None), None, "a robot that reads nothing");

        let bare = pb::ScanReport {
            task_id: Uuid::from_u128(5).to_string(),
            ..Default::default()
        };
        let report = frame(Some(bare)).expect("a reading");
        assert_eq!(
            (report.id, report.slot, report.source, report.moment),
            (None, None, None, ScanMoment::Seated)
        );
        let nowhere = pb::ScanReport {
            task_id: "not a uuid".to_owned(),
            ..Default::default()
        };
        assert_eq!(frame(Some(nowhere)), None);
    }
}
