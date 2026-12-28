use std::time::Duration;

use probe_device::{PioAddress, PioPeer};
use probe_device_pio_virtual::PioResponder;
use probe_world::protocol::PinnedProtocol;

use super::*;

const VALID: u8 = 1 << 0;
const OPEN_REQ: u8 = 1 << 1;

/// A pass through door `id`, the standard radio door as the Solution seeds it.
fn pass(id: &str) -> DoorPass {
    DoorPass {
        equipment_id: id.into(),
        port: format!("{id}-a"),
        before: "N1".into(),
        after: "N2".into(),
        protocol: PinnedProtocol::new(
            "p-door".into(),
            1,
            "RF".into(),
            false,
            probe_world::seeded::standard_body("Probe standard door RF"),
        ),
        comm_id: Some("DOOR01".into()),
        retries: 0,
    }
}

fn peer() -> PioPeer {
    PioPeer::rf(PioAddress::new(b"DOOR01").unwrap()).unwrap()
}

/// A leaf that opens and closes in a millisecond, so the test waits on the host's
/// clock no longer than a few reads.
const FAST: DoorFault = DoorFault::Slow {
    open_ms: 1,
    close_ms: 1,
};

/// Asks the door open three times, apart: long enough for the door to take the
/// request in, then for a door that can open to have opened.
fn ask_open(pio: &mut WorldPio) {
    pio.respond(&peer(), VALID | OPEN_REQ);
    std::thread::sleep(Duration::from_millis(
        probe_handshake::sim::RESPONSE_MS + 20,
    ));
    pio.respond(&peer(), VALID | OPEN_REQ);
    std::thread::sleep(Duration::from_millis(20));
    pio.respond(&peer(), VALID | OPEN_REQ);
}

#[test]
fn a_fault_put_before_any_robot_meets_the_door_takes_hold_once_it_is_built() {
    let doors = DoorWorld::default();
    doors.put("door-1", FAST, 5).unwrap();
    doors
        .put("door-1", DoorFault::Misbehaves(DoorCause::StuckClosed), 7)
        .unwrap();
    assert_eq!(
        doors.doors(),
        [DoorView {
            equipment_id: "door-1".into(),
            open: None,
            faults: vec![
                StandingFault {
                    fault: DoorFault::Misbehaves(DoorCause::StuckClosed),
                    since_ms: 7,
                },
                StandingFault {
                    fault: FAST,
                    since_ms: 5,
                },
            ],
        }],
        "no robot has met it: not built, its faults kept"
    );

    let (mut pio, _) = doors.robot(&pass("door-1")).unwrap();
    ask_open(&mut pio);
    assert_eq!(doors.doors()[0].open, Some(false), "it never opens");

    doors.fix("door-1", "stuck_closed");
    ask_open(&mut pio);
    assert_eq!(doors.doors()[0].open, Some(true));
}

#[test]
fn robots_meeting_one_door_share_it_and_pass_it_one_at_a_time() {
    let doors = DoorWorld::default();
    let (mut first, _) = doors.robot(&pass("door-1")).unwrap();
    let (mut second, _) = doors.robot(&pass("door-1")).unwrap();
    assert!(first.respond(&peer(), VALID).reachable);
    assert!(
        !second.respond(&peer(), VALID).reachable,
        "the door talks to the robot that raised its lines first"
    );
    first.respond(&peer(), 0);
    assert!(second.respond(&peer(), VALID).reachable);

    doors
        .put("door-1", DoorFault::Misbehaves(DoorCause::Silent), 0)
        .unwrap();
    assert!(
        !second.respond(&peer(), VALID).reachable,
        "a fault on the door reaches every robot at it"
    );
}

#[test]
fn a_door_changes_its_misbehaviour_only_once_the_one_standing_is_fixed() {
    let doors = DoorWorld::default();
    let stuck_closed = DoorFault::Misbehaves(DoorCause::StuckClosed);
    let stuck_open = DoorFault::Misbehaves(DoorCause::StuckOpen);
    doors.put("door-1", stuck_closed, 0).unwrap();
    assert_eq!(
        doors.put("door-1", stuck_open, 1),
        Err(DoorFaultError::Standing {
            door: "door-1".into(),
            fault: "stuck_closed",
        })
    );
    doors.put("door-1", stuck_closed, 2).unwrap();
    assert_eq!(
        doors.doors()[0].faults[0].since_ms,
        2,
        "put again, replaced"
    );
    doors.put("door-1", FAST, 3).unwrap();

    doors.fix("door-1", "stuck_open");
    assert_eq!(doors.doors()[0].faults.len(), 2, "stuck_open never stood");
    doors.fix("door-1", "stuck_closed");
    doors.put("door-1", stuck_open, 4).unwrap();

    doors.fix("door-1", "stuck_open");
    doors.fix("door-1", "slow");
    assert!(
        doors.doors().is_empty(),
        "a door no robot has met and no fault stands on is not listed"
    );
    doors.fix("door-2", "slow");
}

#[test]
fn a_door_whose_protocol_cannot_say_where_it_stands_is_not_built() {
    let doors = DoorWorld::default();
    let mut unreadable = pass("door-1");
    for signal in &mut unreadable.protocol.body.signals.equipment_to_robot {
        signal.role = None;
    }
    let error = doors.robot(&unreadable).unwrap_err();
    assert!(error.contains("door-1"), "{error}");
    assert!(doors.doors().is_empty());
    assert!(
        doors.robot(&pass("door-1")).is_ok(),
        "built on the next pass"
    );
}

#[test]
fn faults_read_by_name_with_the_parameters_they_take() {
    for name in DOOR_FAULT_NAMES {
        let params = if name == "slow" {
            json!({ "open_ms": 4000, "close_ms": 2500 })
        } else {
            Value::Null
        };
        let fault = DoorFault::parse(name, &params).unwrap();
        assert_eq!(fault.name(), name);
        assert_eq!(fault.params(), params);
        assert_eq!(DoorFault::parse(name, &fault.params()), Ok(fault));
    }
    assert_eq!(
        DoorFault::parse("stuck_closed", &json!({})),
        Ok(DoorFault::Misbehaves(DoorCause::StuckClosed))
    );

    assert_eq!(
        DoorFault::parse("jammed", &Value::Null),
        Err(DoorFaultError::Unknown("jammed".into()))
    );
    for (name, params) in [
        ("slow", json!({ "open_ms": 4000 })),
        ("slow", json!({ "open_ms": 0, "close_ms": 1 })),
        ("slow", json!({ "open_ms": 1, "close_ms": SLOWEST_MS + 1 })),
        ("slow", json!({ "open_ms": 1.5, "close_ms": 1 })),
        ("slow", json!({ "open_ms": 1, "close_ms": 1, "jam": true })),
        ("error", json!({ "code": 3 })),
        ("error", json!([1])),
    ] {
        assert!(
            matches!(
                DoorFault::parse(name, &params),
                Err(DoorFaultError::Params(_))
            ),
            "{name} {params}"
        );
    }
}
