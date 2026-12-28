//! Contactor (power-relay bank) data types.
//!
//! Layer 1 (behavioural contract) types consumed by
//! [`ContactorPort`](super::port::ContactorPort) implementations and
//! downstream safety / energy-path control code.
//!
//! # Design principles
//!
//! - **State-based command model.** Consumers request a [`RequestableState`]
//!   (`Open` / `Closed`) — drivers drive the physical bank toward that
//!   desired state and report actual state in [`ContactorTelemetry`].
//!   Desired-state re-assertion is idempotent; the command contract lives
//!   in the Port trait.
//! - **Interlock policy lives upstream.** `SoC` gating, charge-station
//!   hand-off, and other safety policies belong to higher-level safety
//!   modules. This Port is a faithful relay driver abstraction
//!   — it does not inspect BMS state or other device ports.
//! - **Bank abstraction.** One [`ContactorPort`](super::port::ContactorPort) instance represents the
//!   full relay bank (Main + Charge + optional Precharge + vendor Custom).
//!   Individual contactors within the bank are addressed by [`ContactorId`].
//! - **Capability gating.** Optional telemetry fields (coil current, coil
//!   temperature, auxiliary-contact feedback, cycle counting, controller
//!   supply voltage, E-Stop input) are declared via
//!   [`ContactorCapability`] — declared capabilities create a hard
//!   presence contract enforced by
//!   [`ContactorTelemetry::validate_for_capabilities`].

use crate::error::ValidationError;

// ── Plausibility constants ────────────────────────────────────────────

/// Lower plausibility bound for coil / controller temperature (°C).
///
/// Below this the reading is treated as a disconnected / shorted sensor
/// rather than a real operating measurement — industrial contactor bodies
/// are rated to −40 °C minimum.
pub const COIL_TEMPERATURE_MIN_C: f32 = -40.0;

/// Upper plausibility bound for coil / controller temperature (°C).
///
/// Above this the coil insulation is past its Class-H/180 rating and the
/// reading is treated as a sensor fault; the corresponding protection flag
/// ([`ContactorProtectionFlags::COIL_OVER_TEMPERATURE`]) takes over reporting.
pub const COIL_TEMPERATURE_MAX_C: f32 = 150.0;

/// Upper plausibility bound for coil-drive current draw (mA).
///
/// Industrial contactor coils typically draw tens to hundreds of mA at
/// hold and up to a few amps briefly during pull-in. Readings above 5 A
/// are interpreted as a stuck-output or shorted-coil sensor fault rather
/// than a real measurement.
pub const COIL_CURRENT_MAX_MA: f32 = 5_000.0;

/// Lower plausibility bound for controller supply voltage (V).
///
/// Drops below 9 V are treated as a brown-out / sensor fault on both
/// 12 V and 24 V nominal systems (12 V low-dropout regulators typically
/// cut out below 8.5 V).
pub const CONTROLLER_SUPPLY_VOLTAGE_MIN_V: f32 = 9.0;

/// Upper plausibility bound for controller supply voltage (V).
///
/// Automotive / industrial 24 V systems occasionally see load-dump
/// transients up to ~30 V; readings above 32 V are treated as a sensor
/// fault — the corresponding
/// [`ContactorProtectionFlags::CONTROLLER_SUPPLY_HIGH`] flag takes over
/// reporting.
pub const CONTROLLER_SUPPLY_VOLTAGE_MAX_V: f32 = 32.0;

const _: () = assert!(COIL_TEMPERATURE_MIN_C < COIL_TEMPERATURE_MAX_C);
const _: () = assert!(COIL_CURRENT_MAX_MA > 0.0);
const _: () = assert!(CONTROLLER_SUPPLY_VOLTAGE_MIN_V < CONTROLLER_SUPPLY_VOLTAGE_MAX_V);
const _: () = assert!(CONTROLLER_SUPPLY_VOLTAGE_MIN_V > 0.0);

// ── ContactorId ───────────────────────────────────────────────────────

/// Which contactor within the bank is being addressed.
///
/// The three standard ids cover essentially every AMR battery-switching
/// topology:
///
/// - [`Main`](Self::Main) — gates traction / drive power.
/// - [`Charge`](Self::Charge) — gates the external charge port.
/// - [`Precharge`](Self::Precharge) — inrush-limiting relay, closed briefly
///   before `Main` (capability-gated by
///   [`ContactorCapability::PRECHARGE`]).
///
/// [`Custom`](Self::Custom) reserves an 8-bit vendor namespace for bank
/// topologies not covered by the three standard roles (e.g., isolated
/// peripheral supplies, or individually exposed parallel-redundant relays).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContactorId {
    /// Traction / drive-power main contactor.
    Main,
    /// External charge-port contactor.
    Charge,
    /// Precharge (inrush-limit) relay. Only populated when
    /// [`ContactorCapability::PRECHARGE`] is declared.
    Precharge,
    /// Vendor-defined contactor outside the standard three.
    Custom(u8),
}

impl ContactorId {
    /// `true` when the id is one of the three standard roles (`Main`,
    /// `Charge`, `Precharge`).
    #[must_use]
    pub const fn is_standard(self) -> bool {
        matches!(self, Self::Main | Self::Charge | Self::Precharge)
    }
}

impl std::fmt::Display for ContactorId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Main => f.write_str("Main"),
            Self::Charge => f.write_str("Charge"),
            Self::Precharge => f.write_str("Precharge"),
            Self::Custom(v) => write!(f, "Custom({v})"),
        }
    }
}

// ── ContactorState ────────────────────────────────────────────────────

/// Physical state of a single contactor.
///
/// State transitions are constrained by
/// [`ContactorState::allows_transition_to`]. Drivers MUST report only
/// physically plausible transitions and MUST NOT teleport across the
/// transient states — `Closed` cannot directly become `Open`; it passes
/// through `Opening`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContactorState {
    /// Contacts open, no current path. Resting safe state.
    Open,
    /// Precharge sequence in progress — inrush-limiting relay closed and
    /// bus voltage rising. Only reachable when
    /// [`ContactorCapability::PRECHARGE`] is declared.
    PreCharging,
    /// Contacts closed, current path conducting normally.
    Closed,
    /// Drop-out sequence in progress — coil de-energised, contacts parting.
    Opening,
    /// Weld fault detected — contacts are stuck closed and cannot be opened
    /// by the driver. Terminal from the consumer's view; recovery requires
    /// manual hardware intervention followed by driver re-initialisation
    /// (which falls outside this transition graph).
    Welded,
    /// Non-terminal hardware / control fault (coil open, controller supply
    /// out-of-range, firmware fault, etc.). Contacts are assumed open for
    /// safety; recovery transitions to [`Open`](Self::Open) once the driver
    /// clears the underlying cause. `Fault` is a **trap state w.r.t. weld
    /// detection** — a welded contact must be identified during operation
    /// (not after a `Fault` trip), otherwise driver re-init is the only
    /// recovery. See
    /// [`allows_transition_to`](Self::allows_transition_to) for the full
    /// rule set.
    Fault,
}

impl ContactorState {
    /// `true` when the contacts are physically conducting current —
    /// [`Closed`](Self::Closed) or [`Welded`](Self::Welded).
    ///
    /// Safety consumers that need to know whether energy is flowing
    /// through the bank MUST use this predicate (e.g., "is it safe to
    /// disconnect the charge cable?"). Distinguish from
    /// [`is_controllably_closed`](Self::is_controllably_closed), which
    /// excludes `Welded` because the driver cannot open a welded contact
    /// on demand.
    #[must_use]
    pub const fn is_conducting(self) -> bool {
        matches!(self, Self::Closed | Self::Welded)
    }

    /// `true` when the contacts form a conducting path AND the driver
    /// retains open-on-command authority — only [`Closed`](Self::Closed)
    /// qualifies.
    ///
    /// [`Welded`](Self::Welded) also conducts but is excluded because the
    /// driver cannot open it on command; consumers looking for "closed
    /// and controllable" MUST use this helper instead of
    /// [`is_conducting`](Self::is_conducting).
    #[must_use]
    pub const fn is_controllably_closed(self) -> bool {
        matches!(self, Self::Closed)
    }

    /// `true` when the contacts are confirmed open (no conducting path).
    #[must_use]
    pub const fn is_open_path(self) -> bool {
        matches!(self, Self::Open)
    }

    /// `true` when the contactor is mid-transition (driver actively driving
    /// the relay, neither end state yet reached).
    #[must_use]
    pub const fn is_transient(self) -> bool {
        matches!(self, Self::PreCharging | Self::Opening)
    }

    /// `true` when the state is terminal from the Port consumer's view —
    /// only [`Welded`](Self::Welded) qualifies. Driver re-init can leave
    /// this state but it is not reachable through
    /// [`allows_transition_to`](Self::allows_transition_to).
    #[must_use]
    pub const fn is_terminal_fault(self) -> bool {
        matches!(self, Self::Welded)
    }

    /// Gate physically plausible state transitions.
    ///
    /// Rules:
    /// - Self-transitions are always allowed (treated as "stay in state").
    /// - Operating states (`Open` / `PreCharging` / `Closed` / `Opening`)
    ///   may trip to `Welded` or `Fault` at any time.
    /// - `Welded` is terminal from the consumer's view.
    /// - `Fault` recovers to `Open` once the driver clears the cause. It
    ///   is **NOT** allowed to trip directly to `Welded` — weld detection
    ///   must happen during normal operation before the contactor enters
    ///   `Fault`; otherwise driver re-init is the only recovery.
    /// - `Closed ↔ Open` must pass through `Opening` / `PreCharging` —
    ///   no teleportation across transients.
    #[must_use]
    pub const fn allows_transition_to(self, next: Self) -> bool {
        match self {
            Self::Open => matches!(
                next,
                Self::Open | Self::PreCharging | Self::Closed | Self::Welded | Self::Fault,
            ),
            Self::PreCharging => matches!(
                next,
                Self::PreCharging | Self::Closed | Self::Open | Self::Welded | Self::Fault,
            ),
            Self::Closed => matches!(
                next,
                Self::Closed | Self::Opening | Self::Welded | Self::Fault,
            ),
            Self::Opening => matches!(
                next,
                Self::Opening | Self::Open | Self::Welded | Self::Fault,
            ),
            Self::Welded => matches!(next, Self::Welded),
            Self::Fault => matches!(next, Self::Fault | Self::Open),
        }
    }
}

// ── RequestableState ──────────────────────────────────────────────────

/// Subset of [`ContactorState`] that a Port consumer may request.
///
/// Transient states (`PreCharging`, `Opening`) are driver-internal and
/// never requested by callers. Fault states (`Welded`, `Fault`) are
/// driver-reported observations — they cannot be requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RequestableState {
    /// Open the contacts.
    Open,
    /// Close the contacts. When [`ContactorCapability::PRECHARGE`] is
    /// declared on the same id, the driver is expected to run the
    /// precharge sequence internally before reporting `Closed`.
    Closed,
}

impl RequestableState {
    /// Canonical [`ContactorState`] corresponding to the request.
    #[must_use]
    pub const fn as_state(self) -> ContactorState {
        match self {
            Self::Open => ContactorState::Open,
            Self::Closed => ContactorState::Closed,
        }
    }
}

impl std::fmt::Display for RequestableState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => f.write_str("Open"),
            Self::Closed => f.write_str("Closed"),
        }
    }
}

// ── TransitionResult ──────────────────────────────────────────────────

/// Outcome of the most recent transition the driver attempted on a
/// contactor.
///
/// Reported as [`ContactorSnapshot::last_transition_result`]; `None` on
/// the snapshot means no transition has been attempted since boot or the
/// last driver reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionResult {
    /// Transition command accepted, physical motion in progress.
    Pending,
    /// Desired state reached. Confirmation is by auxiliary-contact
    /// feedback when [`ContactorCapability::AUX_FEEDBACK`] is declared,
    /// otherwise by driver-internal criteria (elapsed time, coil-current
    /// decay profile).
    Completed,
    /// Desired state not reached within the driver's transition budget.
    /// The contactor is reported in [`ContactorState::Fault`] or its last
    /// observed state; check [`ContactorTelemetry::protection_flags`] for
    /// the specific cause.
    TimedOut,
    /// Hardware refused the command (e.g., a weld-detected contactor
    /// cannot be opened via coil drive). The contactor reports
    /// [`ContactorState::Welded`] or [`ContactorState::Fault`] with
    /// matching protection flags.
    Rejected,
}

// ── ContactorCapability ───────────────────────────────────────────────

/// What optional features the contactor bank supports / reports.
///
/// Algorithms check capabilities once at initialization and rely on the
/// declared fields being populated on every subsequent telemetry frame.
/// Use bitwise OR to combine:
/// `PRECHARGE | AUX_FEEDBACK | COIL_CURRENT_MONITOR`.
///
/// # Capability vs. value contracts
///
/// A *declared* capability creates a contract: the corresponding field
/// MUST be present on every telemetry frame, validated by
/// [`ContactorTelemetry::validate_for_capabilities`]. An *undeclared*
/// capability makes no claim — the field may be present (extra info) or
/// `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContactorCapability(u16);

impl ContactorCapability {
    /// Dedicated precharge (inrush-limit) relay present. When declared,
    /// [`ContactorId::Precharge`] appears in
    /// [`ContactorPort::supported_ids`](super::port::ContactorPort::supported_ids)
    /// and the [`ContactorState::PreCharging`] transient state is
    /// reachable.
    pub const PRECHARGE: Self = Self(1 << 0);
    /// Driver performs hardware or software weld detection and reports
    /// [`ContactorState::Welded`] +
    /// [`ContactorProtectionFlags::WELD_DETECTED`] when a stuck-closed
    /// contact is observed.
    pub const WELD_DETECTION: Self = Self(1 << 1);
    /// Driver reads the auxiliary / mirror contact and populates
    /// [`ContactorSnapshot::aux_feedback_matches`] on every frame.
    pub const AUX_FEEDBACK: Self = Self(1 << 2);
    /// Driver monitors coil-drive current and populates
    /// [`ContactorSnapshot::coil_current_ma`].
    pub const COIL_CURRENT_MONITOR: Self = Self(1 << 3);
    /// Driver monitors coil / mechanism temperature and populates
    /// [`ContactorSnapshot::coil_temperature_c`].
    pub const COIL_TEMPERATURE: Self = Self(1 << 4);
    /// Driver tracks actuation cycles for contactor-life accounting and
    /// populates [`ContactorSnapshot::cycle_count`].
    pub const CYCLE_COUNTING: Self = Self(1 << 5);
    /// Driver monitors controller-internal temperature and populates
    /// [`ContactorTelemetry::controller_temperature_c`].
    pub const CONTROLLER_TEMPERATURE: Self = Self(1 << 6);
    /// Driver monitors controller supply voltage and populates
    /// [`ContactorTelemetry::controller_supply_voltage_v`]. Usually paired
    /// with [`ContactorProtectionFlags::CONTROLLER_SUPPLY_LOW`] /
    /// [`ContactorProtectionFlags::CONTROLLER_SUPPLY_HIGH`] for
    /// brown-out / load-dump reporting.
    pub const SUPPLY_VOLTAGE_MONITOR: Self = Self(1 << 7);
    /// Hardware enforces mutual exclusion between `Main` and `Charge`
    /// contactors (mechanical interlock, PTC-based, or a dedicated safety
    /// controller). When declared, software consumers MAY skip the dual
    /// close-prevention check — the HW guarantees only one of the two can
    /// be closed at any time.
    pub const CHARGE_SEPARATION_INTERLOCK: Self = Self(1 << 8);
    /// Driver observes a dedicated E-Stop input line and populates
    /// [`ContactorTelemetry::estop_asserted`]. When the line is asserted
    /// the bank is held open regardless of requested state.
    pub const EMERGENCY_STOP_INPUT: Self = Self(1 << 9);
    /// Driver supports a remote-reset command that clears a
    /// [`ContactorState::Fault`] back to [`ContactorState::Open`]. The
    /// command surface lives in
    /// [`ContactorPort`](super::port::ContactorPort); when this
    /// capability is NOT declared, only driver re-init can clear a
    /// `Fault`.
    pub const REMOTE_RESET: Self = Self(1 << 10);

    const ALL_BITS: u16 = (1 << 11) - 1;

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

impl std::ops::BitOr for ContactorCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for ContactorCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for ContactorCapability {
    type Output = Self;
    /// Complement across declared capability bits only — high bits of `u16`
    /// outside [`ContactorCapability::all`] never flip on. Same convention
    /// as [`crate::bms::BmsCapability`].
    fn not(self) -> Self {
        Self((!self.0) & Self::ALL_BITS)
    }
}

impl std::ops::Sub for ContactorCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── ContactorProtectionFlags ──────────────────────────────────────────

/// Active protection / fault flags reported by the contactor bank.
///
/// 12 flags grouped into 4 logical categories:
/// **Coil** (3), **Auxiliary** (2), **Sequence** (3), **Controller** (4).
///
/// Unlike [`crate::bms::BmsProtectionFlags`] every flag here is a real
/// fault — there is no informational "state" group. [`has_any_fault`] is
/// therefore equivalent to "any flag set".
///
/// [`has_any_fault`]: Self::has_any_fault
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContactorProtectionFlags(u32);

impl ContactorProtectionFlags {
    // ── Coil (group 1) ──
    /// Coil-drive circuit is open — no current flows when the driver
    /// asserts the close command.
    pub const COIL_OPEN_CIRCUIT: Self = Self(1 << 0);
    /// Coil / body temperature exceeded
    /// [`COIL_TEMPERATURE_MAX_C`] — drive is inhibited to protect the
    /// winding.
    pub const COIL_OVER_TEMPERATURE: Self = Self(1 << 1);
    /// Coil-drive current exceeded [`COIL_CURRENT_MAX_MA`] — typically
    /// indicates a shorted coil or a stuck coil driver.
    pub const COIL_OVERCURRENT: Self = Self(1 << 2);

    // ── Auxiliary (group 2) ──
    /// The auxiliary / mirror contact disagrees with the main contact
    /// state for longer than the driver's debounce window.
    pub const AUX_FEEDBACK_MISMATCH: Self = Self(1 << 3);
    /// Driver detected a welded (stuck-closed) main contact. Always
    /// accompanied by [`ContactorState::Welded`].
    pub const WELD_DETECTED: Self = Self(1 << 4);

    // ── Sequence (group 3) ──
    /// Precharge did not reach the target bus voltage within the budget.
    pub const PRECHARGE_TIMEOUT: Self = Self(1 << 5);
    /// Precharge completed but final bus voltage is below the
    /// "ready-to-close-Main" threshold.
    pub const PRECHARGE_VOLTAGE_LOW: Self = Self(1 << 6);
    /// A requested open / close transition did not complete within the
    /// driver's per-command timeout.
    pub const COMMAND_TIMEOUT: Self = Self(1 << 7);

    // ── Controller (group 4) ──
    /// Communication with the relay-bank controller has been lost
    /// (CAN / RS485 / GPIO framing silent).
    pub const CONTROLLER_COMM_LOSS: Self = Self(1 << 8);
    /// Controller supply voltage dropped below operating range.
    pub const CONTROLLER_SUPPLY_LOW: Self = Self(1 << 9);
    /// Controller supply voltage rose above operating range.
    pub const CONTROLLER_SUPPLY_HIGH: Self = Self(1 << 10);
    /// Controller firmware reported an internal fault (POR, watchdog,
    /// memory, etc.).
    pub const CONTROLLER_FIRMWARE_FAULT: Self = Self(1 << 11);

    // ── Group masks ──

    /// All coil-related flags (group 1).
    pub const GROUP_COIL: Self = Self(0x7);
    /// All auxiliary-contact flags (group 2).
    pub const GROUP_AUX: Self = Self(0x18);
    /// All sequence / timing flags (group 3).
    pub const GROUP_SEQUENCE: Self = Self(0xE0);
    /// All controller-level flags (group 4).
    pub const GROUP_CONTROLLER: Self = Self(0xF00);

    const ALL_BITS: u32 = (1 << 12) - 1;

    /// All 12 flags — every declared flag is a real fault.
    pub const ALL_FAULTS: Self = Self(Self::ALL_BITS);

    /// No flags set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All 12 flags set.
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
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `true` if any group-1 (coil) fault is set.
    #[must_use]
    pub const fn has_coil_fault(self) -> bool {
        (self.0 & Self::GROUP_COIL.0) != 0
    }

    /// `true` if any group-2 (auxiliary) fault is set.
    #[must_use]
    pub const fn has_aux_fault(self) -> bool {
        (self.0 & Self::GROUP_AUX.0) != 0
    }

    /// `true` if any group-3 (sequence) fault is set.
    #[must_use]
    pub const fn has_sequence_fault(self) -> bool {
        (self.0 & Self::GROUP_SEQUENCE.0) != 0
    }

    /// `true` if any group-4 (controller) fault is set.
    #[must_use]
    pub const fn has_controller_fault(self) -> bool {
        (self.0 & Self::GROUP_CONTROLLER.0) != 0
    }

    /// `true` if any fault is set — equivalent to `bits() != 0` since all
    /// declared flags are faults.
    #[must_use]
    pub const fn has_any_fault(self) -> bool {
        (self.0 & Self::ALL_FAULTS.0) != 0
    }
}

impl std::ops::BitOr for ContactorProtectionFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for ContactorProtectionFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for ContactorProtectionFlags {
    type Output = Self;
    /// Complement across declared flag bits only.
    fn not(self) -> Self {
        Self((!self.0) & Self::ALL_BITS)
    }
}

impl std::ops::Sub for ContactorProtectionFlags {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── ContactorSnapshot ─────────────────────────────────────────────────

/// Per-contactor telemetry snapshot.
///
/// One snapshot per supported [`ContactorId`] appears in
/// [`ContactorTelemetry::snapshots`]. Optional fields (`coil_current_ma`,
/// `coil_temperature_c`, `aux_feedback_matches`, `cycle_count`) are
/// length-gated by the bank-level [`ContactorCapability`].
#[derive(Debug, Clone, PartialEq)]
pub struct ContactorSnapshot {
    /// Which contactor this snapshot describes.
    pub id: ContactorId,
    /// Observed physical state.
    pub state: ContactorState,
    /// Coil-drive current (mA). `Some` when
    /// [`ContactorCapability::COIL_CURRENT_MONITOR`] is declared.
    pub coil_current_ma: Option<f32>,
    /// Coil / body temperature (°C). `Some` when
    /// [`ContactorCapability::COIL_TEMPERATURE`] is declared.
    pub coil_temperature_c: Option<f32>,
    /// `Some(true)` when the auxiliary / mirror contact agrees with the
    /// reported `state`, `Some(false)` on mismatch. Populated when
    /// [`ContactorCapability::AUX_FEEDBACK`] is declared.
    ///
    /// Not debounced: a contact still moving disagrees for a moment, so a
    /// `Some(false)` alone is no fault. A disagreement that outlasts the driver's
    /// debounce window is [`ContactorProtectionFlags::AUX_FEEDBACK_MISMATCH`], and
    /// that flag is what raises the alarm.
    pub aux_feedback_matches: Option<bool>,
    /// Cumulative actuation count. Populated when
    /// [`ContactorCapability::CYCLE_COUNTING`] is declared.
    pub cycle_count: Option<u32>,
    /// Outcome of the most recent requested transition. `None` when no
    /// transition has been attempted since the driver last reset.
    pub last_transition_result: Option<TransitionResult>,
}

// ── ContactorTelemetry ────────────────────────────────────────────────

/// One telemetry frame from a contactor bank.
///
/// Drivers MUST call [`validate`](Self::validate) and
/// [`validate_for_capabilities`](Self::validate_for_capabilities) before
/// publishing — Layer 1 consumers (safety, energy path) rely on the
/// invariants those checks enforce.
///
/// # Snapshot contract
///
/// Each [`ContactorPort::supported_ids`](super::port::ContactorPort::supported_ids)
/// entry MUST appear exactly once in `snapshots`. Duplicates are rejected
/// by [`validate`](Self::validate); missing ids are rejected by
/// [`validate_for_capabilities`](Self::validate_for_capabilities).
#[derive(Debug, Clone, PartialEq)]
pub struct ContactorTelemetry {
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// One snapshot per supported contactor id. Duplicate ids are a
    /// structural error caught by [`validate`](Self::validate).
    pub snapshots: Vec<ContactorSnapshot>,
    /// Bank-level protection and fault flags.
    pub protection_flags: ContactorProtectionFlags,
    /// Bank controller internal temperature (°C). `Some` when
    /// [`ContactorCapability::CONTROLLER_TEMPERATURE`] is declared.
    pub controller_temperature_c: Option<f32>,
    /// Bank controller supply voltage (V). `Some` when
    /// [`ContactorCapability::SUPPLY_VOLTAGE_MONITOR`] is declared.
    pub controller_supply_voltage_v: Option<f32>,
    /// E-Stop line asserted. `Some(true)` when the input is currently
    /// pulled; populated when
    /// [`ContactorCapability::EMERGENCY_STOP_INPUT`] is declared.
    pub estop_asserted: Option<bool>,
}

impl ContactorTelemetry {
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
                    return Err(ValidationError::ContactorDuplicateId {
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
                check_coil_temperature("coil_temperature_c", t)?;
            }
        }

        if let Some(t) = self.controller_temperature_c {
            check_coil_temperature("controller_temperature_c", t)?;
        }

        if let Some(v) = self.controller_supply_voltage_v {
            check_controller_supply_voltage(v)?;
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
    /// - [`ValidationError::ContactorSnapshotMissingId`] when a
    ///   `supported_ids` entry has no matching snapshot.
    /// - [`ValidationError::ContactorCapabilityFieldMissing`] when a
    ///   declared capability's field is absent on any snapshot, when
    ///   [`ContactorCapability::PRECHARGE`] is declared but
    ///   [`ContactorId::Precharge`] is missing from `supported_ids`, or
    ///   when a bank-level declared capability has a `None` field
    ///   (controller temperature, supply voltage, E-Stop input).
    pub fn validate_for_capabilities(
        &self,
        capabilities: ContactorCapability,
        supported_ids: &[ContactorId],
    ) -> Result<(), ValidationError> {
        for &id in supported_ids {
            if !self.snapshots.iter().any(|s| s.id == id) {
                return Err(ValidationError::ContactorSnapshotMissingId {
                    id: format!("{id}"),
                });
            }
        }

        if capabilities.contains(ContactorCapability::PRECHARGE)
            && !supported_ids.contains(&ContactorId::Precharge)
        {
            return Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "PRECHARGE",
                field: "supported_ids[Precharge]",
            });
        }

        if capabilities.contains(ContactorCapability::CONTROLLER_TEMPERATURE)
            && self.controller_temperature_c.is_none()
        {
            return Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "CONTROLLER_TEMPERATURE",
                field: "controller_temperature_c",
            });
        }

        if capabilities.contains(ContactorCapability::SUPPLY_VOLTAGE_MONITOR)
            && self.controller_supply_voltage_v.is_none()
        {
            return Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "SUPPLY_VOLTAGE_MONITOR",
                field: "controller_supply_voltage_v",
            });
        }

        if capabilities.contains(ContactorCapability::EMERGENCY_STOP_INPUT)
            && self.estop_asserted.is_none()
        {
            return Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "EMERGENCY_STOP_INPUT",
                field: "estop_asserted",
            });
        }

        for s in &self.snapshots {
            if capabilities.contains(ContactorCapability::COIL_CURRENT_MONITOR)
                && s.coil_current_ma.is_none()
            {
                return Err(ValidationError::ContactorCapabilityFieldMissing {
                    capability: "COIL_CURRENT_MONITOR",
                    field: "coil_current_ma",
                });
            }
            if capabilities.contains(ContactorCapability::COIL_TEMPERATURE)
                && s.coil_temperature_c.is_none()
            {
                return Err(ValidationError::ContactorCapabilityFieldMissing {
                    capability: "COIL_TEMPERATURE",
                    field: "coil_temperature_c",
                });
            }
            if capabilities.contains(ContactorCapability::AUX_FEEDBACK)
                && s.aux_feedback_matches.is_none()
            {
                return Err(ValidationError::ContactorCapabilityFieldMissing {
                    capability: "AUX_FEEDBACK",
                    field: "aux_feedback_matches",
                });
            }
            if capabilities.contains(ContactorCapability::CYCLE_COUNTING) && s.cycle_count.is_none()
            {
                return Err(ValidationError::ContactorCapabilityFieldMissing {
                    capability: "CYCLE_COUNTING",
                    field: "cycle_count",
                });
            }
        }

        Ok(())
    }
}

// ── Internal validation helpers ───────────────────────────────────────

fn check_coil_current_ma(value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || !(0.0..=COIL_CURRENT_MAX_MA).contains(&value) {
        return Err(ValidationError::ContactorValueOutOfRange {
            field: "coil_current_ma",
            value: f64::from(value),
            min: 0.0,
            max: f64::from(COIL_CURRENT_MAX_MA),
        });
    }
    Ok(())
}

fn check_coil_temperature(field: &'static str, value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || !(COIL_TEMPERATURE_MIN_C..=COIL_TEMPERATURE_MAX_C).contains(&value) {
        return Err(ValidationError::ContactorValueOutOfRange {
            field,
            value: f64::from(value),
            min: f64::from(COIL_TEMPERATURE_MIN_C),
            max: f64::from(COIL_TEMPERATURE_MAX_C),
        });
    }
    Ok(())
}

fn check_controller_supply_voltage(value: f32) -> Result<(), ValidationError> {
    if !value.is_finite()
        || !(CONTROLLER_SUPPLY_VOLTAGE_MIN_V..=CONTROLLER_SUPPLY_VOLTAGE_MAX_V).contains(&value)
    {
        return Err(ValidationError::ContactorValueOutOfRange {
            field: "controller_supply_voltage_v",
            value: f64::from(value),
            min: f64::from(CONTROLLER_SUPPLY_VOLTAGE_MIN_V),
            max: f64::from(CONTROLLER_SUPPLY_VOLTAGE_MAX_V),
        });
    }
    Ok(())
}
