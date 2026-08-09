//! Brake (mechanical holding / parking brake) data types.
//!
//! Layer 1 (행동 계약) types consumed by
//! [`BrakePort`](super::port::BrakePort) implementations and downstream
//! safety / motion-control / E-Stop code. TASK-089B (MS-010 Phase 1 Layer 1).
//!
//! # Design principles
//!
//! - **Meaning-based command model.** Consumers request a
//!   [`RequestableBrakeState`] (`Engaged` / `Released`) — the driver drives
//!   the physical brake toward that desired state and reports actual state
//!   in [`BrakeTelemetry`]. Re-asserting the same desired state is
//!   idempotent.
//! - **Power-logic is a driver detail.** Whether the physical brake is a
//!   spring-engaged (fail-safe, power-to-release) or power-engaged
//!   (power-to-engage) design is hidden behind the Port. Drivers MAY report
//!   the kind via [`BrakePowerLogic`] when
//!   [`BrakeCapability::POWER_LOGIC_REPORTING`] is declared, but consumers
//!   SHOULD NOT branch their command logic on it — the driver is
//!   responsible for wiring `desired=Engaged` to whatever electrical action
//!   actually engages the hardware.
//! - **Bank abstraction.** One [`BrakePort`](super::port::BrakePort)
//!   instance represents every addressable brake on the vehicle. Individual
//!   brakes are addressed by [`BrakeId`].
//! - **Capability gating.** Optional telemetry fields (coil current, coil
//!   temperature, release-switch feedback, power-logic kind) are declared
//!   via [`BrakeCapability`] — declared capabilities create a hard presence
//!   contract enforced by
//!   [`BrakeTelemetry::validate_for_capabilities`].
//! - **Safety integration is upstream.** Wiring E-Stop / Critical /
//!   Emergency `AlarmGrade` onto [`BrakeState::Engaged`] is out of scope for
//!   TASK-089B — that belongs to a later safety-runtime TASK
//!   (MS-005 / MS-010 / ADR-005 follow-up).

use crate::error::ValidationError;

// ── Plausibility constants ────────────────────────────────────────────

/// Lower plausibility bound for coil / body temperature (°C).
///
/// Matches industrial solenoid / brake-coil envelopes (contactor bodies,
/// holding-brake coils, servo holding magnets are all rated to −40 °C
/// minimum). Below this the reading is treated as a disconnected /
/// shorted sensor rather than a real measurement.
pub const COIL_TEMPERATURE_MIN_C: f32 = -40.0;

/// Upper plausibility bound for coil / body temperature (°C).
///
/// Matches Class-H / 180 rated magnet wire — readings above this are
/// treated as a sensor fault, and
/// [`BrakeProtectionFlags::COIL_OVER_TEMPERATURE`] takes over reporting.
pub const COIL_TEMPERATURE_MAX_C: f32 = 150.0;

/// Upper plausibility bound for coil-drive current (mA).
///
/// Holding-brake and parking-brake coils typically draw tens to hundreds
/// of mA at hold and up to a few amps briefly during pull-in / release.
/// Readings above 5 A are interpreted as a stuck-output or shorted-coil
/// sensor fault rather than a real measurement.
pub const COIL_CURRENT_MAX_MA: f32 = 5_000.0;

const _: () = assert!(COIL_TEMPERATURE_MIN_C < COIL_TEMPERATURE_MAX_C);
const _: () = assert!(COIL_CURRENT_MAX_MA > 0.0);

// ── BrakeId ───────────────────────────────────────────────────────────

/// Which brake within the vehicle is being addressed.
///
/// The four standard roles cover essentially every AGV/AMR brake topology:
///
/// - [`DriveAxleFront`](Self::DriveAxleFront) / [`DriveAxleRear`](Self::DriveAxleRear) —
///   axle-level service brakes on 2-axle platforms (differential / tricycle / bicycle).
/// - [`Parking`](Self::Parking) — dedicated parking brake (often separate
///   from service brakes).
/// - [`MotorIntegrated`](Self::MotorIntegrated) — holding brake integrated
///   into an individual drive-motor gearbox, indexed by `axle_idx` (`0` for
///   the first axle, `1` for the second, etc.). Used on 4-wheel-independent
///   and swerve-drive platforms where every drive module has its own
///   holding brake.
///
/// [`Custom`](Self::Custom) reserves an 8-bit vendor namespace for
/// topologies outside the four standard roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrakeId {
    /// Front-axle service brake.
    DriveAxleFront,
    /// Rear-axle service brake.
    DriveAxleRear,
    /// Dedicated parking brake.
    Parking,
    /// Holding brake integrated into the drive motor at the given axle
    /// index. `axle_idx` is 0-based and vehicle-specific.
    MotorIntegrated(u8),
    /// Vendor-defined brake outside the four standard roles.
    Custom(u8),
}

impl BrakeId {
    /// `true` when the id is one of the three role-based standard values
    /// (`DriveAxleFront`, `DriveAxleRear`, `Parking`). `MotorIntegrated`
    /// and `Custom` are considered non-standard because they carry a
    /// vehicle-specific index / tag.
    #[must_use]
    pub const fn is_standard(self) -> bool {
        matches!(
            self,
            Self::DriveAxleFront | Self::DriveAxleRear | Self::Parking,
        )
    }
}

impl std::fmt::Display for BrakeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DriveAxleFront => f.write_str("DriveAxleFront"),
            Self::DriveAxleRear => f.write_str("DriveAxleRear"),
            Self::Parking => f.write_str("Parking"),
            Self::MotorIntegrated(i) => write!(f, "MotorIntegrated({i})"),
            Self::Custom(v) => write!(f, "Custom({v})"),
        }
    }
}

// ── BrakeState ────────────────────────────────────────────────────────

/// Observed physical state of a single brake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrakeState {
    /// Brake fully engaged — preventing motion.
    Engaged,
    /// Brake fully released — free to move.
    Released,
    /// Mid-transition — driver actively moving between `Engaged` and
    /// `Released`, neither end state yet reached.
    Transitioning,
    /// Hardware / control fault (coil open, supply out-of-range, release
    /// switch stuck, command timeout, etc.). The brake is assumed
    /// **engaged** for safety — recovery transitions to `Engaged` once the
    /// driver clears the cause. `Fault` is not a terminal state; drivers
    /// MAY clear it via [`BrakePort::reset_bank`](super::port::BrakePort::reset_bank)
    /// when [`BrakeCapability::REMOTE_RESET`] is declared.
    Fault,
}

impl BrakeState {
    /// `true` when the brake is preventing motion — [`Engaged`](Self::Engaged)
    /// or [`Fault`](Self::Fault). Fault is treated as engaged because the
    /// safe-default interpretation of an unknown brake state is "holding".
    #[must_use]
    pub const fn is_holding(self) -> bool {
        matches!(self, Self::Engaged | Self::Fault)
    }

    /// `true` when the brake is known-released and motion is unimpeded.
    /// Only [`Released`](Self::Released) qualifies — `Transitioning` is
    /// treated conservatively as still-holding from a motion-permission
    /// standpoint.
    #[must_use]
    pub const fn is_free(self) -> bool {
        matches!(self, Self::Released)
    }

    /// `true` when the brake is mid-transition.
    #[must_use]
    pub const fn is_transient(self) -> bool {
        matches!(self, Self::Transitioning)
    }

    /// `true` when the observed state is a fault.
    #[must_use]
    pub const fn is_fault(self) -> bool {
        matches!(self, Self::Fault)
    }
}

// ── RequestableBrakeState ─────────────────────────────────────────────

/// Subset of [`BrakeState`] that a Port consumer may request.
///
/// Transient (`Transitioning`) and fault (`Fault`) states are
/// driver-reported observations, not requestable commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RequestableBrakeState {
    /// Engage the brake (prevent motion). On off-브레이크 (spring-engaged)
    /// hardware this typically means cutting coil power; on on-브레이크
    /// (power-engaged) hardware it means applying coil power. The driver
    /// hides this wiring from the consumer.
    Engaged,
    /// Release the brake (allow motion). Opposite electrical action to
    /// `Engaged`, again hidden by the driver.
    Released,
}

impl RequestableBrakeState {
    /// Canonical [`BrakeState`] corresponding to the request.
    #[must_use]
    pub const fn as_state(self) -> BrakeState {
        match self {
            Self::Engaged => BrakeState::Engaged,
            Self::Released => BrakeState::Released,
        }
    }
}

impl std::fmt::Display for RequestableBrakeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Engaged => f.write_str("Engaged"),
            Self::Released => f.write_str("Released"),
        }
    }
}

// ── BrakeMounting ─────────────────────────────────────────────────────

/// Where the brake is installed on the drivetrain.
///
/// "No brake" is not a variant here: it is represented by constructing no
/// Port instance (or instantiating a stub with empty `supported_ids()`),
/// so the enum only names mountings that actually exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrakeMounting {
    /// Brake is integrated into the motor / gearbox assembly (no separate
    /// driver channel — coil wiring follows the motor controller).
    Embedded,
    /// Brake is an external unit with its own driver channel / relay /
    /// coil driver (typical parking-brake configuration).
    External,
}

// ── BrakePowerLogic ───────────────────────────────────────────────────

/// How the brake hardware is wired with respect to electrical power.
///
/// Exposed to consumers **for reporting only** when
/// [`BrakeCapability::POWER_LOGIC_REPORTING`] is declared — consumer
/// command logic MUST NOT branch on this value. The driver is responsible
/// for translating `desired=Engaged` / `desired=Released` into whichever
/// electrical action engages / releases the particular hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrakePowerLogic {
    /// Off-브레이크 / fail-safe / spring-engaged / power-to-release.
    /// Power OFF → Engaged. Standard choice for ISO 13849 fail-safe
    /// designs — power loss or wiring failure leaves the vehicle braked.
    SpringEngaged,
    /// On-브레이크 / power-engaged / power-to-engage.
    /// Power ON → Engaged. Non-fail-safe — requires an independent UPS or
    /// E-Stop circuit for power loss handling.
    PowerEngaged,
}

// ── TransitionResult ──────────────────────────────────────────────────

/// Outcome of the most recent transition the driver attempted on a brake.
///
/// Reported as [`BrakeSnapshot::last_transition_result`]; `None` on the
/// snapshot means no transition has been attempted since boot or the last
/// driver reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionResult {
    /// Transition command accepted, physical motion in progress.
    Pending,
    /// Desired state reached. Confirmation is by release-switch feedback
    /// when [`BrakeCapability::RELEASE_SWITCH_FEEDBACK`] is declared,
    /// otherwise by driver-internal criteria (elapsed time, coil-current
    /// decay profile).
    Completed,
    /// Desired state not reached within the driver's transition budget.
    /// The brake is reported in [`BrakeState::Fault`] or its last observed
    /// state; check [`BrakeTelemetry::protection_flags`] for the specific
    /// cause.
    TimedOut,
    /// Hardware refused the command (e.g., supply out-of-range blocked the
    /// coil driver). The brake reports [`BrakeState::Fault`] with matching
    /// protection flags.
    Rejected,
}

// ── BrakeCapability ───────────────────────────────────────────────────

/// What optional features the brake bank supports / reports.
///
/// Algorithms check capabilities once at initialization and rely on the
/// declared fields being populated on every subsequent telemetry frame.
/// Use bitwise OR to combine:
/// `COIL_CURRENT | COIL_TEMPERATURE | RELEASE_SWITCH_FEEDBACK`.
///
/// # Capability vs. value contracts
///
/// A *declared* capability creates a contract: the corresponding field
/// MUST be present on every telemetry frame, validated by
/// [`BrakeTelemetry::validate_for_capabilities`]. An *undeclared*
/// capability makes no claim — the field may be present (extra info) or
/// `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BrakeCapability(u16);

impl BrakeCapability {
    /// Driver monitors coil-drive current and populates
    /// [`BrakeSnapshot::coil_current_ma`] on every frame.
    pub const COIL_CURRENT: Self = Self(1 << 0);
    /// Driver monitors coil / body temperature and populates
    /// [`BrakeSnapshot::coil_temperature_c`] on every frame.
    pub const COIL_TEMPERATURE: Self = Self(1 << 1);
    /// Driver observes a dedicated release-switch (limit switch /
    /// micro-switch / Hall effect sensor on the brake armature) and
    /// populates [`BrakeSnapshot::release_switch_feedback`] on every frame.
    /// Primarily used to detect "power applied but brake did not actually
    /// release" (on-브레이크) or "power removed but brake did not
    /// actually engage" (off-브레이크) conditions.
    pub const RELEASE_SWITCH_FEEDBACK: Self = Self(1 << 2);
    /// Driver reports the hardware power-logic kind in
    /// [`BrakeSnapshot::power_logic`] on every frame. Reporting-only —
    /// consumers MUST NOT branch command logic on the reported value.
    pub const POWER_LOGIC_REPORTING: Self = Self(1 << 3);
    /// Driver supports a remote-reset command that clears
    /// [`BrakeState::Fault`] back to [`BrakeState::Engaged`]. The command
    /// surface lives in [`BrakePort`](super::port::BrakePort); when this
    /// capability is NOT declared, only driver re-init can clear a
    /// `Fault`.
    pub const REMOTE_RESET: Self = Self(1 << 4);

    const ALL_BITS: u16 = (1 << 5) - 1;

    /// No capabilities.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All declared capabilities.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::ALL_BITS)
    }

    /// Combine two capability sets (bitwise OR).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `true` when every bit set in `other` is also set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// `true` when at least one bit set in `other` is also set in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }
}

impl std::ops::BitOr for BrakeCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for BrakeCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for BrakeCapability {
    type Output = Self;
    /// Complement across declared capability bits only — high bits of `u16`
    /// outside [`BrakeCapability::all`] never flip on. Same convention as
    /// [`crate::contactor::ContactorCapability`].
    fn not(self) -> Self {
        Self((!self.0) & Self::ALL_BITS)
    }
}

impl std::ops::Sub for BrakeCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── BrakeProtectionFlags ──────────────────────────────────────────────

/// Active protection / fault flags reported by the brake bank.
///
/// 6 flags grouped into 3 logical categories:
/// **Coil** (3), **Sequence** (2), **Supply** (1).
///
/// Every flag is a real fault — there is no informational "state" group.
/// [`has_any_fault`] is therefore equivalent to "any flag set".
///
/// [`has_any_fault`]: Self::has_any_fault
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BrakeProtectionFlags(u16);

impl BrakeProtectionFlags {
    // ── Coil (group 1) ──
    /// Coil-drive circuit is open — no current flows when the driver
    /// asserts the release command (on-브레이크) or cannot verify coil
    /// presence (off-브레이크).
    pub const COIL_OPEN_CIRCUIT: Self = Self(1 << 0);
    /// Coil / body temperature exceeded
    /// [`COIL_TEMPERATURE_MAX_C`] — drive is inhibited to protect the
    /// winding.
    pub const COIL_OVER_TEMPERATURE: Self = Self(1 << 1);
    /// Coil-drive current exceeded [`COIL_CURRENT_MAX_MA`] — typically
    /// indicates a shorted coil or a stuck coil driver.
    pub const COIL_OVER_CURRENT: Self = Self(1 << 2);

    // ── Sequence (group 2) ──
    /// `desired=Released` was asserted but
    /// [`BrakeSnapshot::release_switch_feedback`] did not report released
    /// within the driver's release-timeout budget. Indicates the brake is
    /// mechanically stuck engaged despite electrical command.
    pub const RELEASE_TIMEOUT: Self = Self(1 << 3);
    /// `desired=Engaged` was asserted but
    /// [`BrakeSnapshot::release_switch_feedback`] continued to report
    /// released beyond the driver's engage-timeout budget. Indicates the
    /// brake is mechanically stuck released despite electrical command.
    pub const ENGAGE_TIMEOUT: Self = Self(1 << 4);

    // ── Supply (group 3) ──
    /// Supply voltage feeding the coil driver dropped below operating
    /// range. On fail-safe (off-브레이크) designs this naturally engages
    /// the brake; on power-engaged (on-브레이크) designs it is a loss of
    /// control.
    pub const SUPPLY_VOLTAGE_LOW: Self = Self(1 << 5);

    // ── Group masks ──

    /// All coil-related flags (group 1).
    pub const GROUP_COIL: Self = Self(0x7);
    /// All sequence / timing flags (group 2).
    pub const GROUP_SEQUENCE: Self = Self(0x18);
    /// All supply flags (group 3).
    pub const GROUP_SUPPLY: Self = Self(0x20);

    const ALL_BITS: u16 = (1 << 6) - 1;

    /// All 6 flags — every declared flag is a real fault.
    pub const ALL_FAULTS: Self = Self(Self::ALL_BITS);

    /// No flags set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All 6 flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::ALL_BITS)
    }

    /// Combine two flag sets (bitwise OR).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `true` when every bit in `other` is set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// `true` when at least one bit in `other` is set in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// `true` if any group-1 (coil) fault is set.
    #[must_use]
    pub const fn has_coil_fault(self) -> bool {
        (self.0 & Self::GROUP_COIL.0) != 0
    }

    /// `true` if any group-2 (sequence) fault is set.
    #[must_use]
    pub const fn has_sequence_fault(self) -> bool {
        (self.0 & Self::GROUP_SEQUENCE.0) != 0
    }

    /// `true` if any group-3 (supply) fault is set.
    #[must_use]
    pub const fn has_supply_fault(self) -> bool {
        (self.0 & Self::GROUP_SUPPLY.0) != 0
    }

    /// `true` if any fault is set — equivalent to `bits() != 0` since all
    /// declared flags are faults.
    #[must_use]
    pub const fn has_any_fault(self) -> bool {
        (self.0 & Self::ALL_FAULTS.0) != 0
    }
}

impl std::ops::BitOr for BrakeProtectionFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for BrakeProtectionFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for BrakeProtectionFlags {
    type Output = Self;
    /// Complement across declared flag bits only.
    fn not(self) -> Self {
        Self((!self.0) & Self::ALL_BITS)
    }
}

impl std::ops::Sub for BrakeProtectionFlags {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── BrakeSnapshot ─────────────────────────────────────────────────────

/// Per-brake telemetry snapshot.
///
/// One snapshot per supported [`BrakeId`] appears in
/// [`BrakeTelemetry::snapshots`]. Optional fields are gated by the
/// bank-level [`BrakeCapability`].
#[derive(Debug, Clone, PartialEq)]
pub struct BrakeSnapshot {
    /// Which brake this snapshot describes.
    pub id: BrakeId,
    /// Observed physical state.
    pub state: BrakeState,
    /// Coil-drive current (mA). `Some` when
    /// [`BrakeCapability::COIL_CURRENT`] is declared.
    pub coil_current_ma: Option<f32>,
    /// Coil / body temperature (°C). `Some` when
    /// [`BrakeCapability::COIL_TEMPERATURE`] is declared.
    pub coil_temperature_c: Option<f32>,
    /// `Some(true)` when the release switch reports the brake as released,
    /// `Some(false)` when engaged. Populated when
    /// [`BrakeCapability::RELEASE_SWITCH_FEEDBACK`] is declared.
    pub release_switch_feedback: Option<bool>,
    /// Hardware power-logic kind. Populated when
    /// [`BrakeCapability::POWER_LOGIC_REPORTING`] is declared. Reporting
    /// only — consumer command logic MUST NOT branch on this.
    pub power_logic: Option<BrakePowerLogic>,
    /// Outcome of the most recent requested transition. `None` when no
    /// transition has been attempted since the driver last reset.
    pub last_transition_result: Option<TransitionResult>,
}

// ── BrakeTelemetry ────────────────────────────────────────────────────

/// One telemetry frame from a brake bank.
///
/// Drivers MUST call [`validate`](Self::validate) and
/// [`validate_for_capabilities`](Self::validate_for_capabilities) before
/// publishing — Layer 1 consumers (safety, motion) rely on the invariants
/// those checks enforce.
///
/// # Snapshot contract
///
/// Each [`BrakePort::supported_ids`](super::port::BrakePort::supported_ids)
/// entry MUST appear exactly once in `snapshots`. Duplicates are rejected
/// by [`validate`](Self::validate); missing ids are rejected by
/// [`validate_for_capabilities`](Self::validate_for_capabilities).
#[derive(Debug, Clone, PartialEq)]
pub struct BrakeTelemetry {
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// One snapshot per supported brake id. Duplicate ids are a
    /// structural error caught by [`validate`](Self::validate).
    pub snapshots: Vec<BrakeSnapshot>,
    /// Bank-level protection and fault flags.
    pub protection_flags: BrakeProtectionFlags,
}

impl BrakeTelemetry {
    /// Structural validation — checks finiteness, range, and snapshot
    /// uniqueness. Does NOT cross-check against capabilities — use
    /// [`validate_for_capabilities`](Self::validate_for_capabilities) for
    /// that.
    ///
    /// # Errors
    ///
    /// Returns the first violated invariant as a [`ValidationError`].
    pub fn validate(&self) -> Result<(), ValidationError> {
        for (i, s1) in self.snapshots.iter().enumerate() {
            for s2 in &self.snapshots[i + 1..] {
                if s1.id == s2.id {
                    return Err(ValidationError::BrakeDuplicateId {
                        id: format!("{}", s1.id),
                    });
                }
            }
        }

        for s in &self.snapshots {
            if let Some(c) = s.coil_current_ma {
                check_coil_current_ma(c)?;
            }
            if let Some(t) = s.coil_temperature_c {
                check_coil_temperature(t)?;
            }
        }

        Ok(())
    }

    /// Cross-check the frame against the port's declared capabilities and
    /// supported ids. Call AFTER [`validate`](Self::validate) on the
    /// driver side — this method checks contract presence, not value
    /// sanity.
    ///
    /// # Errors
    ///
    /// - [`ValidationError::BrakeSnapshotMissingId`] when a
    ///   `supported_ids` entry has no matching snapshot.
    /// - [`ValidationError::BrakeCapabilityFieldMissing`] when a declared
    ///   capability's field is absent on any snapshot.
    pub fn validate_for_capabilities(
        &self,
        capabilities: BrakeCapability,
        supported_ids: &[BrakeId],
    ) -> Result<(), ValidationError> {
        for &id in supported_ids {
            if !self.snapshots.iter().any(|s| s.id == id) {
                return Err(ValidationError::BrakeSnapshotMissingId {
                    id: format!("{id}"),
                });
            }
        }

        for s in &self.snapshots {
            if capabilities.contains(BrakeCapability::COIL_CURRENT) && s.coil_current_ma.is_none() {
                return Err(ValidationError::BrakeCapabilityFieldMissing {
                    capability: "COIL_CURRENT",
                    field: "coil_current_ma",
                });
            }
            if capabilities.contains(BrakeCapability::COIL_TEMPERATURE)
                && s.coil_temperature_c.is_none()
            {
                return Err(ValidationError::BrakeCapabilityFieldMissing {
                    capability: "COIL_TEMPERATURE",
                    field: "coil_temperature_c",
                });
            }
            if capabilities.contains(BrakeCapability::RELEASE_SWITCH_FEEDBACK)
                && s.release_switch_feedback.is_none()
            {
                return Err(ValidationError::BrakeCapabilityFieldMissing {
                    capability: "RELEASE_SWITCH_FEEDBACK",
                    field: "release_switch_feedback",
                });
            }
            if capabilities.contains(BrakeCapability::POWER_LOGIC_REPORTING)
                && s.power_logic.is_none()
            {
                return Err(ValidationError::BrakeCapabilityFieldMissing {
                    capability: "POWER_LOGIC_REPORTING",
                    field: "power_logic",
                });
            }
        }

        Ok(())
    }
}

// ── Internal validation helpers ───────────────────────────────────────

fn check_coil_current_ma(value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || !(0.0..=COIL_CURRENT_MAX_MA).contains(&value) {
        return Err(ValidationError::BrakeValueOutOfRange {
            field: "coil_current_ma",
            value: f64::from(value),
            min: 0.0,
            max: f64::from(COIL_CURRENT_MAX_MA),
        });
    }
    Ok(())
}

fn check_coil_temperature(value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || !(COIL_TEMPERATURE_MIN_C..=COIL_TEMPERATURE_MAX_C).contains(&value) {
        return Err(ValidationError::BrakeValueOutOfRange {
            field: "coil_temperature_c",
            value: f64::from(value),
            min: f64::from(COIL_TEMPERATURE_MIN_C),
            max: f64::from(COIL_TEMPERATURE_MAX_C),
        });
    }
    Ok(())
}
