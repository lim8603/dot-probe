//! Types for the Protective Stop port.
//!
//! [`SafetyZone`] classifies safety scanner zones by urgency (smallest =
//! most urgent). Variants are ordered so that `derive(Ord)` gives
//! `HardwareProtective < SoftwareProtective < Warning < Custom(_)`.
//!
//! - [`HardwareProtective`](SafetyZone::HardwareProtective) — requires physical
//!   reset button press after an operator verifies the situation.
//! - [`SoftwareProtective`](SafetyZone::SoftwareProtective) — auto-resumes
//!   when the zone clears.
//! - [`Warning`](SafetyZone::Warning) — speed reduction, no stop required.
//!
//! [`ProtectiveStopCapability`] declares which features a driver supports.

use std::fmt;
use std::ops::{BitAnd, BitOr, Not, Sub};

// ── SafetyZone ─────────────────────────────────────────────

/// Classification of safety scanner zones, ordered by urgency.
///
/// Variants are declared most-urgent-first so that `derive(Ord)` yields
/// `HardwareProtective < SoftwareProtective < Warning < Custom(0) < …`.
/// This lets consumers use `violated_zones.iter().min()` to pick the
/// most critical breach.
///
/// Used as a parameter to
/// [`ProtectiveStopPort::is_zone_violated`](super::ProtectiveStopPort::is_zone_violated)
/// to query whether a specific zone category has been breached.
///
/// # Zone semantics
///
/// | Zone | Action | Resume |
/// |------|--------|--------|
/// | `HardwareProtective` | Protective stop (latch) | Physical reset button |
/// | `SoftwareProtective` | Protective stop | Auto-resumes when zone clears |
/// | `Warning` | Speed reduction | Immediate (object leaves zone) |
/// | `Custom(n)` | Application-defined | Application-defined |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SafetyZone {
    /// Hardware-protective zone — protective stop triggers and the system
    /// latches until a physical Reset button is pressed.
    ///
    /// An operator must verify the situation on-site before clearing.
    /// Most urgent zone level.
    HardwareProtective,

    /// Software-protective zone — protective stop triggers, but the system
    /// auto-resumes when the detected object leaves the zone.
    ///
    /// Software controls the resume logic; no manual intervention required.
    SoftwareProtective,

    /// Warning zone — object detected at a distance that warrants speed
    /// reduction, but does not require a protective stop.
    ///
    /// The system reduces speed while the zone is violated and resumes
    /// normal speed immediately when the zone clears.
    Warning,

    /// Application-defined zone identified by index (0–255).
    ///
    /// Covers vendor-specific or site-specific zones that do not map to
    /// the three standard categories (e.g., charging dock approach, shelf
    /// access restriction). Least urgent in the default ordering.
    Custom(u8),
}

impl fmt::Display for SafetyZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HardwareProtective => write!(f, "HardwareProtective"),
            Self::SoftwareProtective => write!(f, "SoftwareProtective"),
            Self::Warning => write!(f, "Warning"),
            Self::Custom(idx) => write!(f, "Custom({idx})"),
        }
    }
}

// ── ProtectiveStopCapability ───────────────────────────────

/// Capability flags for a
/// [`ProtectiveStopPort`](super::ProtectiveStopPort) driver.
///
/// Consumers check these flags to determine which features are meaningful:
///
/// - An E-Stop-only device declares `E_STOP` — zone queries always return
///   `false`.
/// - A safety scanner declares `E_STOP | ZONE_MONITORING` — both
///   `emergency_stop_active()` and `is_zone_violated()` return meaningful
///   data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProtectiveStopCapability(u16);

impl ProtectiveStopCapability {
    /// Hardware E-Stop relay/button detection.
    pub const E_STOP: Self = Self(1 << 0);

    /// [`SafetyZone`] monitoring — `is_zone_violated()` returns meaningful
    /// data.
    pub const ZONE_MONITORING: Self = Self(1 << 1);

    /// Zone muting support (temporary zone bypass during automated loading,
    /// docking, etc.).
    pub const MUTING: Self = Self(1 << 2);

    /// Switchable field sets: the device takes a set number and reports the set it
    /// has active, and may report several warning fields
    /// ([`ProtectiveStopPort::warning_fields_violated`](super::ProtectiveStopPort::warning_fields_violated)).
    pub const FIELD_SETS: Self = Self(1 << 3);

    /// Safety-rated speed monitoring: the device reads the wheel encoders and cuts the
    /// drive through its own outputs when the robot is faster than the active field set
    /// allows, reporting it through
    /// [`ProtectiveStopPort::speed_monitor_tripped`](super::ProtectiveStopPort::speed_monitor_tripped).
    pub const SPEED_MONITORING: Self = Self(1 << 4);

    /// The device tests itself and reports the result through
    /// [`ProtectiveStopPort::self_test`](super::ProtectiveStopPort::self_test).
    pub const SELF_TEST: Self = Self(1 << 5);

    /// Returns an empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns the full capability set with all known flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(
            Self::E_STOP.0
                | Self::ZONE_MONITORING.0
                | Self::MUTING.0
                | Self::FIELD_SETS.0
                | Self::SPEED_MONITORING.0
                | Self::SELF_TEST.0,
        )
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

impl BitOr for ProtectiveStopCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for ProtectiveStopCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for ProtectiveStopCapability {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::all().0)
    }
}

impl Sub for ProtectiveStopCapability {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── SelfTest ───────────────────────────────────────────────

/// What a protective-stop device's own self test found, as the device reports it.
///
/// The robot does not test its stop sources by hand: it reads what the safety
/// controller or scanner found about itself. See ADR-090.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SelfTest {
    /// The device reports no result. From a device without
    /// [`SELF_TEST`](ProtectiveStopCapability::SELF_TEST) it means it does not test
    /// itself, which nothing can confirm, so it raises no warning. From one with it,
    /// it means not yet: start-up waits for the result until the device's
    /// [`self_test_deadline`](super::ProtectiveStopPort::self_test_deadline).
    #[default]
    NotReported,
    Passed,
    /// The device found itself unfit to guard the robot.
    Failed,
}
