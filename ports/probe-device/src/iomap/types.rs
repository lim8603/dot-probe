//! `IoMap` data types — signal-value container for `SoftPLC` / `ModbusTCP` /
//! `EtherCAT` I/O maps.
//!
//! TASK-081B (MS-010 Phase 1). The `IoMap` is a flat
//! `signal_name → value` container: drivers publish a single snapshot
//! per polling cycle, and consumers (including higher-level behavioural
//! ports such as `ProtectiveStopPort` / `IndicatorPort`) read scalar signals
//! by name. Signal-key → hardware-address binding is a driver-side
//! configuration concern and is deliberately **not** part of the Layer 1
//! contract.

use crate::error::ValidationError;
use std::collections::HashMap;

/// A single scalar signal value exchanged through an `IoMap`.
///
/// Covers the canonical set of fieldbus data types. Drivers responsible
/// for byte-order / sign / scaling normalisation before publish;
/// consumers see only the decoded value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IoSignalValue {
    /// Single discrete bit (`Modbus` coil, `EtherCAT` DI/DO bit).
    Bool(bool),
    /// Unsigned 16-bit holding register / input register.
    U16(u16),
    /// Unsigned 32-bit register pair.
    U32(u32),
    /// Signed 32-bit register pair — common for encoder counts.
    I32(i32),
    /// IEEE-754 single-precision (2 consecutive `Modbus` registers).
    F32(f32),
}

impl IoSignalValue {
    /// Human-readable kind tag used in validation diagnostics.
    #[must_use]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Bool(_) => "Bool",
            Self::U16(_) => "U16",
            Self::U32(_) => "U32",
            Self::I32(_) => "I32",
            Self::F32(_) => "F32",
        }
    }

    /// Extract the boolean value, panicking if the variant does not match.
    ///
    /// Consumers that have checked the expected kind (e.g., via
    /// capability flags / driver configuration) can treat this as
    /// infallible; the `try_as_*` accessors are available for the
    /// fallible path.
    ///
    /// # Panics
    ///
    /// Panics if the variant is not [`IoSignalValue::Bool`].
    #[must_use]
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(v) => *v,
            other => panic!("expected Bool, got {}", other.kind_name()),
        }
    }

    /// Extract the `u16` value, panicking if the variant does not match.
    ///
    /// See [`as_bool`](Self::as_bool) for the checked-kind contract; use
    /// [`try_as_u16`](Self::try_as_u16) for the fallible path.
    ///
    /// # Panics
    ///
    /// Panics if the variant is not [`IoSignalValue::U16`].
    #[must_use]
    pub fn as_u16(&self) -> u16 {
        match self {
            Self::U16(v) => *v,
            other => panic!("expected U16, got {}", other.kind_name()),
        }
    }

    /// Extract the `u32` value, panicking if the variant does not match.
    ///
    /// See [`as_bool`](Self::as_bool) for the checked-kind contract; use
    /// [`try_as_u32`](Self::try_as_u32) for the fallible path.
    ///
    /// # Panics
    ///
    /// Panics if the variant is not [`IoSignalValue::U32`].
    #[must_use]
    pub fn as_u32(&self) -> u32 {
        match self {
            Self::U32(v) => *v,
            other => panic!("expected U32, got {}", other.kind_name()),
        }
    }

    /// Extract the `i32` value, panicking if the variant does not match.
    ///
    /// See [`as_bool`](Self::as_bool) for the checked-kind contract; use
    /// [`try_as_i32`](Self::try_as_i32) for the fallible path.
    ///
    /// # Panics
    ///
    /// Panics if the variant is not [`IoSignalValue::I32`].
    #[must_use]
    pub fn as_i32(&self) -> i32 {
        match self {
            Self::I32(v) => *v,
            other => panic!("expected I32, got {}", other.kind_name()),
        }
    }

    /// Extract the `f32` value, panicking if the variant does not match.
    ///
    /// See [`as_bool`](Self::as_bool) for the checked-kind contract; use
    /// [`try_as_f32`](Self::try_as_f32) for the fallible path.
    ///
    /// # Panics
    ///
    /// Panics if the variant is not [`IoSignalValue::F32`].
    #[must_use]
    pub fn as_f32(&self) -> f32 {
        match self {
            Self::F32(v) => *v,
            other => panic!("expected F32, got {}", other.kind_name()),
        }
    }

    /// Fallible boolean accessor.
    #[must_use]
    pub fn try_as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    /// Fallible U16 accessor.
    #[must_use]
    pub fn try_as_u16(&self) -> Option<u16> {
        match self {
            Self::U16(v) => Some(*v),
            _ => None,
        }
    }

    /// Fallible U32 accessor.
    #[must_use]
    pub fn try_as_u32(&self) -> Option<u32> {
        match self {
            Self::U32(v) => Some(*v),
            _ => None,
        }
    }

    /// Fallible I32 accessor.
    #[must_use]
    pub fn try_as_i32(&self) -> Option<i32> {
        match self {
            Self::I32(v) => Some(*v),
            _ => None,
        }
    }

    /// Fallible F32 accessor.
    #[must_use]
    pub fn try_as_f32(&self) -> Option<f32> {
        match self {
            Self::F32(v) => Some(*v),
            _ => None,
        }
    }
}

/// Signal-value snapshot published by an [`IoMapPort`] driver.
///
/// `signals` is a flat `tag → value` map. Tags are driver-configured
/// strings (e.g., `"bumper_front"`, `"tower_lamp_red"`,
/// `"encoder_position"`) — the Layer 1 contract does not prescribe any
/// naming convention beyond uniqueness.
///
/// [`IoMapPort`]: crate::iomap::IoMapPort
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`new`](Self::new) + [`insert`](Self::insert).
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct IoMap {
    /// Signal tag → latest value.
    pub signals: HashMap<String, IoSignalValue>,
    /// Monotonic timestamp of this snapshot.
    pub timestamp_ms: u64,
}

impl IoMap {
    /// Construct an empty snapshot at the given timestamp.
    #[must_use]
    pub fn new(timestamp_ms: u64) -> Self {
        Self {
            signals: HashMap::new(),
            timestamp_ms,
        }
    }

    /// Insert or overwrite a signal value.
    pub fn insert(&mut self, key: impl Into<String>, value: IoSignalValue) {
        self.signals.insert(key.into(), value);
    }

    /// Read a signal by tag name.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&IoSignalValue> {
        self.signals.get(key)
    }

    /// Signal count (useful for capability / diagnostic checks).
    #[must_use]
    pub fn len(&self) -> usize {
        self.signals.len()
    }

    /// True if no signals are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }

    /// Validate structural consistency.
    ///
    /// Rejects empty signal keys — the Layer 1 contract requires tags
    /// to be present and uniquely identify a signal. Value kinds are
    /// not inspected: the driver and consumer agree on the expected
    /// kind per tag out-of-band (typically via a generated signal
    /// catalogue).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::IoMapEmptySignalKey`] when any key is
    /// an empty string.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.signals.keys().any(String::is_empty) {
            return Err(ValidationError::IoMapEmptySignalKey);
        }
        Ok(())
    }
}

/// `IoMap` fieldbus capability flags.
///
/// Advertises which signal directions / transport features the driver
/// supports. Algorithms (and higher-level ports that use the `IoMap` as a
/// driver) check capabilities at initialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IoMapCapability(u8);

impl IoMapCapability {
    /// Digital (single-bit) inputs available.
    pub const DIGITAL_IN: Self = Self(0b0000_0001);
    /// Digital outputs available (write API is future work — see
    /// TASK-107 / TASK-108 / TASK-082).
    pub const DIGITAL_OUT: Self = Self(0b0000_0010);
    /// Analog inputs (U16 / U32 / I32 / F32) available.
    pub const ANALOG_IN: Self = Self(0b0000_0100);
    /// Analog outputs available (write API future work).
    pub const ANALOG_OUT: Self = Self(0b0000_1000);
    /// Driver guarantees atomic snapshot of the whole map
    /// (`EtherCAT` PDO cycle / `Modbus` function 23 block read).
    pub const ATOMIC_BLOCK_READ: Self = Self(0b0001_0000);

    /// No capabilities.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All capabilities.
    #[must_use]
    pub const fn all() -> Self {
        Self(0b0001_1111)
    }

    /// Combine two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Check if all bits in `other` are present in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Check if any bits in `other` are present in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits value.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for IoMapCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for IoMapCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for IoMapCapability {
    type Output = Self;
    /// Bitwise complement masked to the declared capability bits.
    fn not(self) -> Self {
        Self((!self.0) & Self::all().0)
    }
}

impl std::ops::Sub for IoMapCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
