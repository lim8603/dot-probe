//! PIO Port trait: the robot's side of a direct handshake with equipment.
//!
//! # Command model
//!
//! ```text
//! ┌──────────────────┐   select_peer / set_outputs   ┌──────────────────┐
//! │  Protocol        │ ────────────────────────────▶ │  PIO driver      │
//! │  executor        │                               │  drives 8 lines  │
//! │                  │ ◀──────── latest_sample ───── │  to the peer,    │
//! │  re-asserts      │                               │  reads its 8     │
//! └──────────────────┘                               └──────────────────┘
//! ```
//!
//! The port moves line levels and nothing else. Which bit means what, which
//! stage comes next and when a stage has waited too long belong to the protocol
//! executor, which reads the protocol; the driver never sees one.

use thiserror::Error;

use crate::device_info::DeviceInfo;

use super::types::{PioCapability, PioMedium, PioPeer, PioSample};

/// Command failure from [`PioPort::select_peer`].
///
/// Reasons are static text: the device thread stages commands inside its
/// real-time cycle, where a failure must not allocate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum PioCommandError {
    /// The module does not speak the peer's medium.
    #[error("the PIO module does not speak {medium}")]
    UnsupportedMedium {
        /// The peer's medium.
        medium: PioMedium,
    },
    /// The module cannot use the peer's address (wrong length, a character it does
    /// not accept, a channel out of range).
    #[error("the PIO module cannot use this address: {reason}")]
    InvalidAddress {
        /// What the driver found wrong.
        reason: &'static str,
    },
    /// The module cannot take commands right now (still connecting, bus silent).
    #[error("the PIO module is unavailable: {reason}")]
    PortUnavailable {
        /// Driver-supplied reason.
        reason: &'static str,
    },
}

/// Read-and-command interface to one PIO module.
///
/// A robot may carry several modules, each its own device behind this port. Which
/// module serves which equipment port is the robot's own configuration.
///
/// # Contract
///
/// - **State-based.** [`select_peer`](Self::select_peer) and
///   [`set_outputs`](Self::set_outputs) declare what the module should be doing;
///   repeating the same call is idempotent, and consumers re-assert every cycle.
/// - **Outputs belong to one peer.** Selecting a different peer, or none, returns
///   the outputs to `0` before the module turns to it, so bits raised for one
///   equipment never reach the next. With no peer selected the outputs stay `0`
///   and `set_outputs` is ignored: an infrared module would otherwise signal
///   whatever equipment it happens to face.
/// - **Line levels.** Output and input bytes are the lines as wired, bit 0 =
///   line 0. An active-low protocol is inverted by its reader, not here.
/// - **A sample is a moment.** [`latest_sample`](Self::latest_sample) reports what
///   the last read heard. Its inputs are `0` unless the link is
///   [`Connected`](super::PioLink::Connected); a link that drops reports
///   [`Connecting`](super::PioLink::Connecting) while the module tries again.
/// - Command methods take `&mut self`: the driver belongs to its device thread,
///   which stages commands for the cycle's next write, so a driver keeps no lock
///   of its own.
pub trait PioPort: DeviceInfo {
    /// The media this module speaks. Consumers check this once at initialization.
    fn capabilities(&self) -> PioCapability;

    /// Declares the peer to talk to, or `None` to talk to none.
    ///
    /// # Errors
    ///
    /// - [`PioCommandError::UnsupportedMedium`]: the module does not speak the
    ///   peer's medium.
    /// - [`PioCommandError::InvalidAddress`]: the driver cannot use the address.
    /// - [`PioCommandError::PortUnavailable`]: the module cannot take commands.
    ///
    /// A refused peer leaves the module with no peer and its outputs at `0`.
    fn select_peer(&mut self, peer: Option<PioPeer>) -> Result<(), PioCommandError>;

    /// The peer currently declared, if any.
    fn peer(&self) -> Option<PioPeer>;

    /// Declares the output lines for the selected peer.
    fn set_outputs(&mut self, lines: u8);

    /// The output lines currently declared: `0` with no peer.
    fn outputs(&self) -> u8;

    /// What the last read heard. `None` before the first read.
    fn latest_sample(&self) -> Option<PioSample>;
}

/// The declared peer and outputs, kept to the [`PioPort`] contract.
///
/// A driver stores its commands here so the rules about whose outputs are whose
/// hold the same way in every driver: a new peer starts from `0`, no peer means
/// `0`, a refused peer leaves none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PioCommands {
    peer: Option<PioPeer>,
    outputs: u8,
}

impl PioCommands {
    /// No peer, outputs `0`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            peer: None,
            outputs: 0,
        }
    }

    /// Declares `peer` for a module that speaks `capabilities`, after the driver's
    /// own `address_check` (the module-specific reading of the address).
    ///
    /// # Errors
    /// [`PioCommandError::UnsupportedMedium`] for a medium outside `capabilities`, or
    /// whatever `address_check` returns. Either way the commands are left with no
    /// peer.
    pub fn select(
        &mut self,
        capabilities: PioCapability,
        peer: Option<PioPeer>,
        address_check: impl FnOnce(&PioPeer) -> Result<(), PioCommandError>,
    ) -> Result<(), PioCommandError> {
        if let Some(next) = peer {
            let accepted = if capabilities.speaks(next.medium()) {
                address_check(&next)
            } else {
                Err(PioCommandError::UnsupportedMedium {
                    medium: next.medium(),
                })
            };
            if let Err(error) = accepted {
                self.release();
                return Err(error);
            }
        }
        if self.peer != peer {
            self.outputs = 0;
            self.peer = peer;
        }
        Ok(())
    }

    /// Talks to no peer.
    pub fn release(&mut self) {
        self.peer = None;
        self.outputs = 0;
    }

    /// Declares the output lines, ignored with no peer.
    pub fn set_outputs(&mut self, lines: u8) {
        if self.peer.is_some() {
            self.outputs = lines;
        }
    }

    /// The declared peer.
    #[must_use]
    pub const fn peer(&self) -> Option<PioPeer> {
        self.peer
    }

    /// The declared output lines.
    #[must_use]
    pub const fn outputs(&self) -> u8 {
        self.outputs
    }
}
