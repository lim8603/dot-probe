//! Types for the PIO port.
//!
//! A PIO module exchanges one byte each way with the equipment the robot works:
//! eight signal lines out, eight in. [`PioPeer`] names that equipment by medium and
//! address, [`PioSample`] is what the module last heard, and [`PioCapability`]
//! declares which media a module speaks.
//!
//! Every type here is `Copy` and fixed in size, so a device cycle that stages a
//! peer, writes outputs and reads a sample never touches the heap.

use std::fmt;
use std::ops::BitOr;

// ── PioMedium ──────────────────────────────────────────────

/// How a PIO module reaches its peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PioMedium {
    /// Infrared: the peer is whatever receiver faces the module, so there is no
    /// address.
    Ir,
    /// Radio: the peer is chosen by address.
    Rf,
}

impl fmt::Display for PioMedium {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ir => write!(f, "IR"),
            Self::Rf => write!(f, "RF"),
        }
    }
}

// ── PioAddress ─────────────────────────────────────────────

/// Longest address a [`PioAddress`] holds, in bytes.
pub const PIO_ADDRESS_MAX: usize = 16;

/// Why an address or a peer was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PioAddressError {
    /// The address is longer than [`PIO_ADDRESS_MAX`] bytes.
    #[error("a PIO address holds at most {PIO_ADDRESS_MAX} bytes, got {len}")]
    TooLong {
        /// Length of the refused address in bytes.
        len: usize,
    },
    /// A radio peer was named without an address.
    #[error("a radio PIO peer needs an address")]
    Empty,
}

/// The address a radio peer is reached by: up to [`PIO_ADDRESS_MAX`] bytes.
///
/// The port carries the bytes and does not read them. What they mean (a module id,
/// an id plus a channel, a fixed-channel id) belongs to the module, so its driver
/// parses them and refuses what its module cannot use. Equipment ports author the
/// address as text, and its UTF-8 bytes are the address.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PioAddress {
    bytes: [u8; PIO_ADDRESS_MAX],
    len: u8,
}

impl PioAddress {
    /// No address, as an infrared peer has.
    pub const EMPTY: Self = Self {
        bytes: [0; PIO_ADDRESS_MAX],
        len: 0,
    };

    /// An address from its bytes.
    ///
    /// # Errors
    /// [`PioAddressError::TooLong`] when `bytes` is longer than [`PIO_ADDRESS_MAX`].
    pub fn new(bytes: &[u8]) -> Result<Self, PioAddressError> {
        if bytes.len() > PIO_ADDRESS_MAX {
            return Err(PioAddressError::TooLong { len: bytes.len() });
        }
        let mut address = Self::EMPTY;
        for (slot, byte) in address.bytes.iter_mut().zip(bytes) {
            *slot = *byte;
            address.len += 1;
        }
        Ok(address)
    }

    /// The address's bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }

    /// Whether the address has no bytes.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl fmt::Debug for PioAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PioAddress({:?})",
            String::from_utf8_lossy(self.as_bytes())
        )
    }
}

// ── PioPeer ────────────────────────────────────────────────

/// The equipment a PIO module talks to.
///
/// Built through [`ir`](Self::ir) or [`rf`](Self::rf), so an infrared peer never
/// carries an address and a radio peer always does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PioPeer {
    medium: PioMedium,
    address: PioAddress,
}

impl PioPeer {
    /// The infrared peer the module faces.
    #[must_use]
    pub const fn ir() -> Self {
        Self {
            medium: PioMedium::Ir,
            address: PioAddress::EMPTY,
        }
    }

    /// The radio peer at `address`.
    ///
    /// # Errors
    /// [`PioAddressError::Empty`] when `address` has no bytes.
    pub const fn rf(address: PioAddress) -> Result<Self, PioAddressError> {
        if address.is_empty() {
            return Err(PioAddressError::Empty);
        }
        Ok(Self {
            medium: PioMedium::Rf,
            address,
        })
    }

    /// How the module reaches the peer.
    #[must_use]
    pub const fn medium(&self) -> PioMedium {
        self.medium
    }

    /// The peer's address, empty for an infrared peer.
    #[must_use]
    pub const fn address(&self) -> &PioAddress {
        &self.address
    }
}

// ── PioLink / PioSample ────────────────────────────────────

/// Whether the module is in touch with the selected peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PioLink {
    /// No peer is selected.
    #[default]
    Disconnected,
    /// A peer is selected and the module is not (or no longer) hearing it.
    Connecting,
    /// The module hears the peer, so [`PioSample::inputs`] is the peer's byte.
    Connected,
}

/// What the module last heard from its peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PioSample {
    /// The peer's eight signal lines as they arrive, bit 0 = line 0. Line levels,
    /// not meanings: an active-low protocol's inversion belongs to the protocol's
    /// reader. Zero unless [`link`](Self::link) is [`PioLink::Connected`].
    pub inputs: u8,
    /// Whether the module is in touch with the peer.
    pub link: PioLink,
}

impl PioSample {
    /// No peer, nothing heard.
    pub const NONE: Self = Self {
        inputs: 0,
        link: PioLink::Disconnected,
    };
}

// ── PioCapability ──────────────────────────────────────────

/// The media a [`PioPort`](super::PioPort) driver speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PioCapability(u8);

impl PioCapability {
    /// Infrared.
    pub const IR: Self = Self(1 << 0);
    /// Radio.
    pub const RF: Self = Self(1 << 1);

    /// No medium.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns `true` if `self` contains all flags in `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// The flag for one medium.
    #[must_use]
    pub const fn of(medium: PioMedium) -> Self {
        match medium {
            PioMedium::Ir => Self::IR,
            PioMedium::Rf => Self::RF,
        }
    }

    /// Whether the driver speaks `medium`.
    #[must_use]
    pub const fn speaks(self, medium: PioMedium) -> bool {
        self.contains(Self::of(medium))
    }

    /// Returns the raw bit representation.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl BitOr for PioCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
