//! `VirtualPio` — behavioural virtual [`PioPort`].
//!
//! Models a PIO module whose peer is a [`PioResponder`]: the equipment's side of
//! the handshake, answering the lines the robot shows it. A virtual robot with it
//! runs the real protocol executor against simulated equipment, and a responder
//! that falls silent or stalls drives the executor's failure paths. See ADR-085.
//!
//! Timing follows the device cycle: a command takes effect on the next write, and
//! the equipment's answer to it arrives on the read after that. A radio peer is
//! heard only after a few reads of contact, like a module that must pair first.
//!
//! [`world`] holds equipment that outlives a handshake and is shared by many robots.
//! The module's own [`LinkCause`] makes it go silent or drop off. See ADR-101.

pub mod world;

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, PioCapability, PioCommandError,
    PioCommands, PioLink, PioMedium, PioPeer, PioPort, PioSample, SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

/// The equipment's answer to one read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PioResponse {
    /// The equipment's eight lines.
    pub inputs: u8,
    /// Whether the equipment is in reach. An unreachable peer leaves the module
    /// trying to connect, hearing nothing.
    pub reachable: bool,
}

/// The equipment a [`VirtualPio`] talks to.
///
/// Called once per read from the device thread, so it must not allocate or block:
/// whatever it needs it prepares when built.
pub trait PioResponder: Send + Sync {
    /// What the equipment answers when the robot shows `outputs` to `peer`.
    ///
    /// `outputs` is `0` until the link is up, because the equipment cannot hear the
    /// robot before then.
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse;
}

impl<F> PioResponder for F
where
    F: FnMut(&PioPeer, u8) -> PioResponse + Send + Sync,
{
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse {
        self(peer, outputs)
    }
}

impl PioResponder for Box<dyn PioResponder> {
    fn respond(&mut self, peer: &PioPeer, outputs: u8) -> PioResponse {
        (**self).respond(peer, outputs)
    }
}

/// Equipment that is never in reach.
#[derive(Debug, Clone, Copy, Default)]
pub struct Silent;

impl PioResponder for Silent {
    fn respond(&mut self, _peer: &PioPeer, _outputs: u8) -> PioResponse {
        PioResponse {
            inputs: 0,
            reachable: false,
        }
    }
}

/// Equipment in reach that always shows the same lines, whatever the robot does.
#[derive(Debug, Clone, Copy)]
pub struct Fixed(pub u8);

impl PioResponder for Fixed {
    fn respond(&mut self, _peer: &PioPeer, _outputs: u8) -> PioResponse {
        PioResponse {
            inputs: self.0,
            reachable: true,
        }
    }
}

/// Behavioural virtual PIO module.
#[derive(Debug)]
pub struct VirtualPio<R> {
    id: String,
    capabilities: PioCapability,
    /// Reads of contact a radio peer needs before it is heard.
    pairing_reads: u32,
    commands: PioCommands,
    /// The peer and outputs as of the last write: what the module is doing now.
    wired_peer: Option<PioPeer>,
    wired_outputs: u8,
    /// Consecutive reads the wired peer has been in reach.
    in_reach: u32,
    sample: Option<PioSample>,
    connected: bool,
    responder: R,
    link: LinkCause,
}

impl<R: PioResponder> VirtualPio<R> {
    /// A module speaking `capabilities` whose peers are answered by `responder`.
    /// A radio peer is heard from its `pairing_reads + 1`-th read in reach on.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: PioCapability,
        pairing_reads: u32,
        responder: R,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities,
            pairing_reads,
            commands: PioCommands::new(),
            wired_peer: None,
            wired_outputs: 0,
            in_reach: 0,
            sample: None,
            connected: false,
            responder,
            link: LinkCause::default(),
        }
    }

    /// The module with its link `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }

    /// The equipment side, for a test to steer between reads.
    pub fn responder_mut(&mut self) -> &mut R {
        &mut self.responder
    }

    /// Whether the module has heard `peer` long enough to be paired with it. An
    /// infrared peer needs no pairing.
    fn paired(&self, peer: PioPeer) -> bool {
        peer.medium() == PioMedium::Ir || self.in_reach > self.pairing_reads
    }

    fn hear(&mut self, peer: PioPeer) -> PioSample {
        let shown = if self.paired(peer) {
            self.wired_outputs
        } else {
            0
        };
        let answer = self.responder.respond(&peer, shown);
        if !answer.reachable {
            self.in_reach = 0;
            return PioSample {
                inputs: 0,
                link: PioLink::Connecting,
            };
        }
        self.in_reach = self.in_reach.saturating_add(1);
        if self.paired(peer) {
            PioSample {
                inputs: answer.inputs,
                link: PioLink::Connected,
            }
        } else {
            PioSample {
                inputs: 0,
                link: PioLink::Connecting,
            }
        }
    }
}

impl<R: PioResponder> DeviceInfo for VirtualPio<R> {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        50.0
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

impl<R: PioResponder> DeviceDriver for VirtualPio<R> {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.sample = Some(match self.wired_peer {
            Some(peer) => self.hear(peer),
            None => PioSample::NONE,
        });
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        if self.wired_peer != self.commands.peer() {
            self.in_reach = 0;
        }
        self.wired_peer = self.commands.peer();
        self.wired_outputs = self.commands.outputs();
        Ok(())
    }
}

impl<R: PioResponder> Connectable for VirtualPio<R> {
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
    /// A restarted module comes back with no peer and its lines low.
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.commands.release();
        self.wired_peer = None;
        self.wired_outputs = 0;
        self.in_reach = 0;
        self.sample = None;
        Ok(())
    }
}

impl<R: PioResponder> PioPort for VirtualPio<R> {
    fn capabilities(&self) -> PioCapability {
        self.capabilities
    }
    fn select_peer(&mut self, peer: Option<PioPeer>) -> Result<(), PioCommandError> {
        self.commands.select(self.capabilities, peer, |_| Ok(()))
    }
    fn peer(&self) -> Option<PioPeer> {
        self.commands.peer()
    }
    fn set_outputs(&mut self, lines: u8) {
        self.commands.set_outputs(lines);
    }
    fn outputs(&self) -> u8 {
        self.commands.outputs()
    }
    fn latest_sample(&self) -> Option<PioSample> {
        self.sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::PioAddress;
    use std::time::Duration;

    fn rf(address: &str) -> PioPeer {
        PioPeer::rf(PioAddress::new(address.as_bytes()).unwrap()).unwrap()
    }

    fn cycle<R: PioResponder>(pio: &mut VirtualPio<R>) -> PioSample {
        pio.write().unwrap();
        pio.read().unwrap();
        pio.latest_sample().unwrap()
    }

    fn connected<R: PioResponder>(responder: R, pairing_reads: u32) -> VirtualPio<R> {
        let mut pio = VirtualPio::new(
            "pio",
            PioCapability::IR | PioCapability::RF,
            pairing_reads,
            responder,
        );
        pio.connect(Duration::ZERO).unwrap();
        pio
    }

    /// Equipment that raises line 1 once it sees the robot's line 0.
    fn ready_when_valid(_peer: &PioPeer, outputs: u8) -> PioResponse {
        PioResponse {
            inputs: if outputs & 0b1 == 0 { 0 } else { 0b10 },
            reachable: true,
        }
    }

    #[test]
    fn a_radio_peer_is_heard_after_pairing() {
        let mut pio = connected(Fixed(0b1010), 2);
        assert_eq!(pio.latest_sample(), None, "nothing read yet");
        assert_eq!(cycle(&mut pio), PioSample::NONE, "no peer");

        pio.select_peer(Some(rf("A"))).unwrap();
        let links: Vec<_> = (0..4).map(|_| cycle(&mut pio)).collect();
        assert_eq!(links[0].link, PioLink::Connecting);
        assert_eq!(links[1].link, PioLink::Connecting);
        assert_eq!(links[1].inputs, 0, "nothing heard while pairing");
        assert_eq!(
            links[2],
            PioSample {
                inputs: 0b1010,
                link: PioLink::Connected
            }
        );
        assert_eq!(links[3].link, PioLink::Connected);
    }

    #[test]
    fn an_infrared_peer_is_heard_at_once() {
        let mut pio = connected(Fixed(0b1), 5);
        pio.select_peer(Some(PioPeer::ir())).unwrap();
        assert_eq!(cycle(&mut pio).link, PioLink::Connected);
    }

    #[test]
    fn the_equipment_answers_the_lines_written_before_the_read() {
        let mut pio = connected(ready_when_valid, 0);
        pio.select_peer(Some(rf("A"))).unwrap();
        assert_eq!(cycle(&mut pio).inputs, 0);
        pio.set_outputs(0b1);
        pio.read().unwrap();
        assert_eq!(
            pio.latest_sample().unwrap().inputs,
            0,
            "not before the write"
        );
        assert_eq!(cycle(&mut pio).inputs, 0b10);
    }

    #[test]
    fn the_equipment_hears_nothing_until_the_radio_link_is_up() {
        let mut seen = Vec::with_capacity(4);
        let mut pio = connected(
            move |_: &PioPeer, outputs: u8| {
                seen.push(outputs);
                PioResponse {
                    inputs: u8::try_from(seen.len()).unwrap(),
                    reachable: true,
                }
            },
            1,
        );
        pio.select_peer(Some(rf("A"))).unwrap();
        pio.set_outputs(0b1);
        assert_eq!(cycle(&mut pio).link, PioLink::Connecting);
        let up = cycle(&mut pio);
        assert_eq!(up.link, PioLink::Connected);
        assert_eq!(up.inputs, 2, "the second answer is the one heard");
    }

    /// Equipment a test moves in and out of reach.
    struct Reach(bool);

    impl PioResponder for Reach {
        fn respond(&mut self, _peer: &PioPeer, _outputs: u8) -> PioResponse {
            PioResponse {
                inputs: 0b1,
                reachable: self.0,
            }
        }
    }

    #[test]
    fn a_peer_out_of_reach_drops_the_link_and_pairs_again_on_return() {
        let mut pio = connected(Reach(true), 1);
        pio.select_peer(Some(rf("A"))).unwrap();
        cycle(&mut pio);
        assert_eq!(cycle(&mut pio).link, PioLink::Connected);

        pio.responder_mut().0 = false;
        assert_eq!(
            cycle(&mut pio),
            PioSample {
                inputs: 0,
                link: PioLink::Connecting
            }
        );
        pio.responder_mut().0 = true;
        assert_eq!(cycle(&mut pio).link, PioLink::Connecting, "pairs again");
        assert_eq!(cycle(&mut pio).link, PioLink::Connected);
    }

    #[test]
    fn a_new_peer_pairs_anew() {
        let mut pio = connected(Fixed(0b1), 1);
        pio.select_peer(Some(rf("A"))).unwrap();
        cycle(&mut pio);
        assert_eq!(cycle(&mut pio).link, PioLink::Connected);
        pio.select_peer(Some(rf("B"))).unwrap();
        assert_eq!(cycle(&mut pio).link, PioLink::Connecting);
        assert_eq!(cycle(&mut pio).link, PioLink::Connected);
    }

    #[test]
    fn silent_equipment_is_never_heard() {
        let mut pio = connected(Silent, 0);
        pio.select_peer(Some(rf("A"))).unwrap();
        for _ in 0..3 {
            assert_eq!(cycle(&mut pio).link, PioLink::Connecting);
        }
    }

    #[test]
    fn a_disconnected_module_fails_its_cycle_and_a_reset_one_has_no_peer() {
        let mut pio = connected(Fixed(0b1), 0);
        pio.select_peer(Some(rf("A"))).unwrap();
        pio.set_outputs(0b1);
        cycle(&mut pio);
        pio.reset().unwrap();
        assert_eq!(pio.peer(), None);
        assert_eq!(pio.outputs(), 0);
        assert_eq!(pio.latest_sample(), None);
        assert_eq!(pio.read().unwrap_err(), DeviceError::NotConnected);
        assert_eq!(pio.write().unwrap_err(), DeviceError::NotConnected);
    }
}
