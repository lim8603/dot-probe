//! PIO Port: a robot's module for direct handshakes with equipment.
//!
//! # Module boundary
//!
//! The port picks a peer and moves eight lines each way. The protocol (which
//! signal sits on which bit, the stages, their timeouts, active-low wiring) is
//! read by the protocol executor above it; a driver never sees one. See ADR-085.

pub mod port;
pub mod stub;
pub mod types;

pub use port::{PioCommandError, PioCommands, PioPort};
pub use stub::StubPio;
pub use types::{
    PIO_ADDRESS_MAX, PioAddress, PioAddressError, PioCapability, PioLink, PioMedium, PioPeer,
    PioSample,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn rf(address: &str) -> PioPeer {
        PioPeer::rf(PioAddress::new(address.as_bytes()).unwrap()).unwrap()
    }

    fn both() -> PioCapability {
        PioCapability::IR | PioCapability::RF
    }

    // ── Address and peer ───────────────────────────────────

    #[test]
    fn an_address_holds_up_to_sixteen_bytes() {
        let full = PioAddress::new(b"0123456789abcdef").unwrap();
        assert_eq!(full.as_bytes(), b"0123456789abcdef");
        assert_eq!(
            PioAddress::new(b"0123456789abcdefg"),
            Err(PioAddressError::TooLong { len: 17 })
        );
        assert!(PioAddress::new(b"").unwrap().is_empty());
    }

    #[test]
    fn addresses_compare_by_their_bytes_only() {
        let short = PioAddress::new(b"AB").unwrap();
        assert_eq!(short, PioAddress::new(b"AB").unwrap());
        assert_ne!(short, PioAddress::new(b"AB\0").unwrap());
        assert_eq!(format!("{short:?}"), "PioAddress(\"AB\")");
    }

    #[test]
    fn an_infrared_peer_has_no_address_and_a_radio_peer_needs_one() {
        assert!(PioPeer::ir().address().is_empty());
        assert_eq!(PioPeer::ir().medium(), PioMedium::Ir);
        assert_eq!(PioPeer::rf(PioAddress::EMPTY), Err(PioAddressError::Empty));
        assert_eq!(rf("STK02A").medium(), PioMedium::Rf);
        assert_eq!(rf("STK02A").address().as_bytes(), b"STK02A");
    }

    #[test]
    fn capabilities_name_the_media_spoken() {
        assert!(PioCapability::RF.speaks(PioMedium::Rf));
        assert!(!PioCapability::RF.speaks(PioMedium::Ir));
        assert!(both().speaks(PioMedium::Ir));
        assert!(!PioCapability::empty().speaks(PioMedium::Rf));
        assert_eq!(both().bits(), 0b11);
    }

    // ── Commands ───────────────────────────────────────────

    #[test]
    fn outputs_are_ignored_with_no_peer() {
        let mut pio = StubPio::new("pio", both());
        pio.set_outputs(0b0000_0010);
        assert_eq!(pio.outputs(), 0);
        assert_eq!(pio.peer(), None);
    }

    #[test]
    fn a_new_peer_starts_from_zero_outputs_and_the_same_peer_keeps_them() {
        let mut pio = StubPio::new("pio", both());
        pio.select_peer(Some(rf("A"))).unwrap();
        pio.set_outputs(0b0000_0110);
        pio.select_peer(Some(rf("A"))).unwrap();
        assert_eq!(pio.outputs(), 0b0000_0110, "re-asserting is idempotent");

        pio.select_peer(Some(rf("B"))).unwrap();
        assert_eq!(pio.outputs(), 0, "bits raised for A never reach B");
        assert_eq!(pio.peer(), Some(rf("B")));

        pio.set_outputs(0b0000_0001);
        pio.select_peer(None).unwrap();
        assert_eq!(pio.outputs(), 0);
        assert_eq!(pio.peer(), None);
    }

    #[test]
    fn a_medium_the_module_does_not_speak_is_refused_and_leaves_no_peer() {
        let mut pio = StubPio::new("pio", PioCapability::RF);
        pio.select_peer(Some(rf("A"))).unwrap();
        pio.set_outputs(0b0000_0010);
        assert_eq!(
            pio.select_peer(Some(PioPeer::ir())),
            Err(PioCommandError::UnsupportedMedium {
                medium: PioMedium::Ir
            })
        );
        assert_eq!(pio.peer(), None);
        assert_eq!(pio.outputs(), 0);
    }

    #[test]
    fn an_address_the_driver_refuses_leaves_no_peer() {
        let mut pio = StubPio::new("pio", both());
        pio.refuse(Some(rf("BAD")));
        pio.select_peer(Some(rf("A"))).unwrap();
        pio.set_outputs(0b1);
        assert!(matches!(
            pio.select_peer(Some(rf("BAD"))),
            Err(PioCommandError::InvalidAddress { .. })
        ));
        assert_eq!(pio.peer(), None);
        assert_eq!(pio.outputs(), 0);
    }

    #[test]
    fn the_stub_reports_the_sample_it_is_given() {
        let mut pio = StubPio::new("pio", both());
        assert_eq!(pio.latest_sample(), None);
        let heard = PioSample {
            inputs: 0b0001_0010,
            link: PioLink::Connected,
        };
        pio.set_sample(Some(heard));
        assert_eq!(pio.latest_sample(), Some(heard));
        assert_eq!(PioSample::default(), PioSample::NONE);
    }
}
