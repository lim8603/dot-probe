//! A PIO module and the handshake that drives it: the handshake decides outside the
//! real-time path, the module's device thread carries out.
//!
//! The handshake's owner holds a [`PioHandle`]: it declares the peer and the lines and
//! reads back what the module heard. The device thread, after every read, takes the
//! latest declaration, stages it for the next write, and publishes the sample. Both
//! sides hand over the latest value only, with no lock and no allocation. The owner
//! also says when a payload is moving: from then on the safety thread, at its own
//! rate, stops the robot if the module's link drops or the module falls silent. See
//! ADR-085.
//!
//! Each change of the declaration takes a new turn, and each sample says the latest
//! turn written before it was read, so the owner can tell a sample that answers its
//! lines from one that still shows the equipment before them. See ADR-108.

use std::sync::Arc;
use std::time::Instant;

use probe_device::{PioPeer, PioPort, PioSample};

use crate::exchange::{LatestReader, LatestWriter};
use crate::process::DEVICE_STALE_MS;
use crate::safety_thread::SafetyInputs;
use crate::write_turn::{RequestTurns, WriteTurn, WriteTurns};

/// What the handshake wants of the PIO module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PioCommand {
    /// The equipment to talk to.
    pub peer: Option<PioPeer>,
    /// The robot's lines, as wired.
    pub lines: u8,
}

/// What the PIO module last heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PioHeard {
    /// The module's latest sample; `None` before its first read.
    pub sample: Option<PioSample>,
    /// Successful reads so far: a count that stops moving means a silent module.
    pub reads: u64,
    /// When the module was last read; `None` before its first read.
    pub read_at: Option<Instant>,
    /// The module refused the declared peer (a medium it does not speak, an address it
    /// cannot use); it talks to no one until a different peer is declared.
    pub refused: bool,
    /// The latest declaration written before the sample was read: the sample answers
    /// every declaration up to this turn ([`PioHandle::asked`]).
    pub answers: WriteTurn,
    /// The sample was read before the latest declaration was written, so it shows
    /// the equipment's answer to the lines before. [`PioHandle::heard`] tells; the
    /// module itself cannot, not knowing what was declared since.
    pub stale: bool,
}

/// A declaration with its turn, as the device thread takes it.
#[derive(Debug, Clone, Copy, Default)]
struct Declared {
    command: PioCommand,
    turn: WriteTurn,
}

/// The handshake owner's end of a PIO module.
pub struct PioHandle {
    commands: LatestWriter<Declared>,
    heard: LatestReader<PioHeard>,
    inputs: Arc<SafetyInputs>,
    turns: RequestTurns<PioCommand>,
}

impl PioHandle {
    /// Declares the peer and the lines; the module takes them on its next cycle.
    /// Returns the declaration's turn, new when it differs from the last one.
    pub fn command(&mut self, command: PioCommand) -> WriteTurn {
        let turn = self.turns.ask(command);
        self.commands.publish(Declared { command, turn });
        turn
    }

    /// The turn of the latest declaration: a sample whose [`PioHeard::answers`]
    /// has reached it was read after the lines in force were written.
    #[must_use]
    pub fn asked(&self) -> WriteTurn {
        self.turns.asked()
    }

    /// What the module last heard, and whether it answers the latest declaration. No sample
    /// from a module that has been silent for [`DEVICE_STALE_MS`] or refused its peer: what
    /// it heard before tells nothing of the equipment now.
    pub fn heard(&mut self) -> PioHeard {
        let heard = self.heard.read();
        let silent = heard
            .read_at
            .is_none_or(|at| at.elapsed().as_millis() >= u128::from(DEVICE_STALE_MS));
        PioHeard {
            sample: heard.sample.filter(|_| !silent && !heard.refused),
            stale: !heard.answers.answers(self.asked()),
            ..heard
        }
    }

    /// Says whether a payload is moving.
    pub fn set_transferring(&self, transferring: bool) {
        self.inputs.set_transferring(transferring);
    }

    /// Reports a handshake that failed while its payload moved: an emergency stop until
    /// a person resets.
    pub fn report_transfer_fault(&self) {
        self.inputs.report_transfer_fault();
    }
}

impl std::fmt::Debug for PioHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PioHandle").finish_non_exhaustive()
    }
}

/// The device thread's end: the work it does after every read.
pub(crate) struct PioDevice {
    commands: LatestReader<Declared>,
    heard: LatestWriter<PioHeard>,
    inputs: Arc<SafetyInputs>,
    reads: u64,
    turns: WriteTurns,
    /// The peer last declared, refused or not, so a refused one is not asked again
    /// every cycle.
    declared: Option<PioPeer>,
    refused: bool,
}

/// Both ends of a PIO module, the owner's and the device thread's.
pub(crate) fn link(inputs: Arc<SafetyInputs>) -> (PioHandle, PioDevice) {
    let (command_writer, command_reader) = crate::exchange::latest(Declared::default());
    let (heard_writer, heard_reader) = crate::exchange::latest(PioHeard::default());
    (
        PioHandle {
            commands: command_writer,
            heard: heard_reader,
            inputs: inputs.clone(),
            turns: RequestTurns::default(),
        },
        PioDevice {
            commands: command_reader,
            heard: heard_writer,
            inputs,
            reads: 0,
            turns: WriteTurns::default(),
            declared: None,
            refused: false,
        },
    )
}

impl PioDevice {
    /// Stages the latest command for the next write and publishes what the read heard.
    pub(crate) fn cycle<D: PioPort + ?Sized>(&mut self, pio: &mut D) {
        let Declared { command, turn } = self.commands.read();
        if command.peer != self.declared {
            self.declared = command.peer;
            self.refused = pio.select_peer(command.peer).is_err();
        }
        pio.set_outputs(command.lines);
        let sample = pio.latest_sample();
        self.reads += 1;
        self.inputs.store_pio_link(sample.map(|s| s.link));
        self.heard.publish(PioHeard {
            sample,
            reads: self.reads,
            read_at: Some(Instant::now()),
            refused: self.refused,
            answers: self.turns.cycle(turn),
            stale: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::{PioAddress, PioCapability, PioLink, StubPio};

    fn peer(address: &[u8]) -> PioPeer {
        PioPeer::rf(PioAddress::new(address).unwrap()).unwrap()
    }

    #[test]
    fn the_module_takes_the_latest_command_and_the_owner_hears_its_sample() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let (mut handle, mut device) = link(Arc::new(inputs));
        let mut pio = StubPio::new("pio", PioCapability::RF);
        let heard = PioSample {
            inputs: 0b0001_0010,
            link: PioLink::Connected,
        };
        pio.set_sample(Some(heard));

        handle.command(PioCommand {
            peer: Some(peer(b"A")),
            lines: 0b10,
        });
        device.cycle(&mut pio);
        assert_eq!(pio.peer(), Some(peer(b"A")));
        assert_eq!(pio.outputs(), 0b10);
        let got = handle.heard();
        assert_eq!(got.sample, Some(heard));
        assert_eq!(got.reads, 1);
        assert!(!got.refused);
        assert_eq!(device.inputs.pio_link(), Some(PioLink::Connected));
    }

    #[test]
    fn a_refused_peer_is_reported_and_not_asked_again_until_it_changes() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let (mut handle, mut device) = link(Arc::new(inputs));
        let mut pio = StubPio::new("pio", PioCapability::IR);
        handle.command(PioCommand {
            peer: Some(peer(b"A")),
            lines: 0b10,
        });
        device.cycle(&mut pio);
        assert!(handle.heard().refused, "an IR module cannot speak RF");
        assert_eq!(pio.peer(), None);
        assert_eq!(pio.outputs(), 0, "no peer, no lines");

        handle.command(PioCommand {
            peer: Some(PioPeer::ir()),
            lines: 0b10,
        });
        device.cycle(&mut pio);
        assert!(!handle.heard().refused);
        assert_eq!(pio.outputs(), 0b10);
    }

    #[test]
    fn a_sample_answers_a_declaration_only_once_read_after_it_was_written() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let (mut handle, mut device) = link(Arc::new(inputs));
        let mut pio = StubPio::new("pio", PioCapability::RF);
        let lines = |lines| PioCommand {
            peer: Some(peer(b"A")),
            lines,
        };
        let open = handle.command(lines(0b01));
        device.cycle(&mut pio);
        assert!(
            !handle.heard().answers.answers(open),
            "staged for the next write"
        );
        device.cycle(&mut pio);
        assert!(
            !handle.heard().answers.answers(open),
            "written after this read"
        );
        assert_eq!(
            handle.command(lines(0b01)),
            open,
            "restating keeps its turn"
        );
        device.cycle(&mut pio);
        assert!(
            handle.heard().answers.answers(open),
            "read after it was written"
        );

        let close = handle.command(lines(0b10));
        assert!(close > open);
        assert_eq!(handle.asked(), close);
        device.cycle(&mut pio);
        let heard = handle.heard();
        assert!(heard.answers.answers(open));
        assert!(
            !heard.answers.answers(close),
            "the lines before are still shown"
        );
        assert!(heard.stale);
        device.cycle(&mut pio);
        device.cycle(&mut pio);
        assert!(!handle.heard().stale);
    }

    #[test]
    fn a_device_cycle_does_not_allocate() {
        let (inputs, _feeds) = SafetyInputs::new(1.0);
        let (mut handle, mut device) = link(Arc::new(inputs));
        let mut pio = StubPio::new("pio", PioCapability::RF | PioCapability::IR);
        pio.set_sample(Some(PioSample {
            inputs: 1,
            link: PioLink::Connected,
        }));
        let peers = [Some(peer(b"0123456789abcdef")), Some(PioPeer::ir()), None];
        assert_no_alloc::assert_no_alloc(|| {
            for (i, peer) in peers.into_iter().cycle().take(30).enumerate() {
                handle.command(PioCommand {
                    peer,
                    lines: u8::try_from(i).unwrap_or(0),
                });
                device.cycle(&mut pio);
                let _ = handle.heard();
            }
        });
        assert_eq!(handle.heard().reads, 30);
    }
}
