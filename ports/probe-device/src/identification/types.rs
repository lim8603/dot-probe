//! Types for the Identification port.
//!
//! [`EntityId`] represents an identified entity (barcode, QR, RFID tag).
//! [`IdSource`] classifies the identification method.
//! [`IdentificationCapability`] declares which readers a driver supports.

use std::fmt;
use std::ops::{BitAnd, BitOr, Not, Sub};

// ── EntityId ───────────────────────────────────────────────

/// An identified entity read by a barcode scanner, QR reader, RFID
/// antenna, or similar device.
///
/// The `value` field holds the raw content (barcode string, QR payload,
/// RFID UID hex, etc.). Interpretation is consumer-specific.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityId {
    /// Raw content of the identification (barcode string, QR payload,
    /// RFID UID, etc.).
    pub value: String,

    /// How the entity was identified.
    pub source: IdSource,

    /// Timestamp (milliseconds since epoch) when the read occurred.
    pub timestamp_ms: u64,
}

// ── ReadState ──────────────────────────────────────────────

/// How the read a reader was asked for last stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReadState {
    /// None was asked for since the device came up.
    #[default]
    Idle,
    /// Under way.
    Reading,
    /// Over: it found a label or tag, or gave up.
    Done,
}

// ── IdSource ───────────────────────────────────────────────

/// Classification of the identification method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdSource {
    /// 1D/2D barcode (Code 128, `DataMatrix`, etc.).
    Barcode,
    /// QR code.
    QrCode,
    /// RFID tag (UHF, HF).
    Rfid,
    /// NFC tag (short-range RFID subset).
    Nfc,
    /// Application-defined source (0–255).
    Custom(u8),
}

impl fmt::Display for IdSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Barcode => write!(f, "Barcode"),
            Self::QrCode => write!(f, "QrCode"),
            Self::Rfid => write!(f, "Rfid"),
            Self::Nfc => write!(f, "Nfc"),
            Self::Custom(idx) => write!(f, "Custom({idx})"),
        }
    }
}

// ── IdentificationCapability ───────────────────────────────

/// Capability flags for an
/// [`IdentificationPort`](super::IdentificationPort) driver.
///
/// Declares which reader types the device supports. A device may support
/// multiple types (e.g., a combo barcode + RFID reader).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IdentificationCapability(u16);

impl IdentificationCapability {
    /// 1D/2D barcode reading.
    pub const BARCODE: Self = Self(1 << 0);

    /// QR code reading.
    pub const QR_CODE: Self = Self(1 << 1);

    /// RFID tag reading.
    pub const RFID: Self = Self(1 << 2);

    /// NFC tag reading.
    pub const NFC: Self = Self(1 << 3);

    /// Returns an empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns the full capability set with all known flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::BARCODE.0 | Self::QR_CODE.0 | Self::RFID.0 | Self::NFC.0)
    }

    /// Returns `true` if `self` contains all flags in `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns `true` if `self` and `other` share at least one flag.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Returns the union of `self` and `other`.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns the raw bit representation.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }
}

impl BitOr for IdentificationCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for IdentificationCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for IdentificationCapability {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::all().0)
    }
}

impl Sub for IdentificationCapability {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
