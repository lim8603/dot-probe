//! `ControlRuntime<P>` — generic control skeleton (ADR-006 §3, ADR-014).
//!
//! ADR-006 §3 observed that a mobile base and a Direct-Control attachment
//! share the *same* control structure — a state machine, a motion loop,
//! safety logic, and a device binding — and only differ in *what* they
//! actuate. `ControlRuntime<P: ControlProfile>` is that shared skeleton,
//! parameterized by a [`ControlProfile`] that names the robot-model family.
//!
//! This module provides the **generic state machine** half of the skeleton:
//! a [`RuntimeMode`] lifecycle with fail-safe transition guards. The motion /
//! safety / device-binding halves are supplied by each family's concrete
//! runtime — see [`crate::attachment_runtime`] for the first instance
//! ([`ProfileFamily::Attachment`]).
//!
//! # Relationship to the mobile control loop
//!
//! The existing [`ControlThread`](crate::control_thread) +
//! [`RobotRuntime`](probe_robot::runtime::RobotRuntime) pair is the de-facto
//! reference implementation of `ControlRuntime<MobileProfile>` — it already
//! drives a mobile base through an equivalent state machine. Folding it onto
//! this generic skeleton is deferred to MS-009 (when concrete kinematics
//! bundles land) to avoid a high-churn rewrite of proven hot-path code;
//! ADR-014 places that work in the `bundles/` layer. This skeleton is built
//! and exercised now by the attachment sub-runtime.

use probe_profile::{ControlProfile, ProfileFamily};

// ── RuntimeMode ──────────────────────────────────────────────────────────

/// The generic lifecycle state shared by every [`ControlProfile`] family.
///
/// Concrete runtimes map their domain state onto these modes (e.g. an
/// attachment maps [`AttachmentState`](probe_attachment::AttachmentState)
/// `Working → Active`, `Holding → Holding`). [`Error`](RuntimeMode::Error)
/// and [`EStop`](RuntimeMode::EStop) are fail-safe states reachable from
/// anywhere; the only way out of them is back to [`Idle`](RuntimeMode::Idle)
/// via [`clear`](ControlRuntime::clear).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RuntimeMode {
    /// At rest, ready to accept work.
    #[default]
    Idle,
    /// Executing a motion / action.
    Active,
    /// Holding a load or position that requires an explicit release
    /// (distinct from [`Idle`](RuntimeMode::Idle): releasing needs a command).
    Holding,
    /// Faulted — requires [`clear`](ControlRuntime::clear) before further work.
    Error,
    /// Emergency-stopped — all motion inhibited until cleared.
    EStop,
}

impl RuntimeMode {
    /// Whether motion / actions are permitted in this mode — i.e. the runtime
    /// is in the operational set ([`Idle`](RuntimeMode::Idle) /
    /// [`Active`](RuntimeMode::Active) / [`Holding`](RuntimeMode::Holding)),
    /// not faulted or emergency-stopped.
    #[must_use]
    pub const fn is_operational(self) -> bool {
        matches!(self, Self::Idle | Self::Active | Self::Holding)
    }

    /// Stable wire encoding for lock-free sharing (see
    /// [`SharedRuntimeMode`](crate::attachment_runtime::SharedRuntimeMode)).
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Active => 1,
            Self::Holding => 2,
            Self::Error => 3,
            Self::EStop => 4,
        }
    }

    /// Decodes a [`as_u8`](RuntimeMode::as_u8) value. Fail-safe: any unknown
    /// value decodes to [`EStop`](RuntimeMode::EStop), never an operational
    /// mode.
    #[must_use]
    pub const fn from_u8(val: u8) -> Self {
        match val {
            0 => Self::Idle,
            1 => Self::Active,
            2 => Self::Holding,
            3 => Self::Error,
            _ => Self::EStop,
        }
    }
}

impl std::fmt::Display for RuntimeMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Idle => "Idle",
            Self::Active => "Active",
            Self::Holding => "Holding",
            Self::Error => "Error",
            Self::EStop => "EStop",
        };
        f.write_str(s)
    }
}

// ── ControlRuntime ───────────────────────────────────────────────────────

/// Generic control skeleton parameterized by a [`ControlProfile`].
///
/// Holds the robot-model identity (`profile`) and the generic
/// [`RuntimeMode`] state machine. Concrete family runtimes embed a
/// `ControlRuntime<P>` to track lifecycle and consult its transition guards,
/// while owning the motion loop and device binding themselves.
#[derive(Debug, Clone)]
pub struct ControlRuntime<P: ControlProfile> {
    profile: P,
    mode: RuntimeMode,
}

impl<P: ControlProfile> ControlRuntime<P> {
    /// Creates a runtime in [`RuntimeMode::Idle`] bound to `profile`.
    pub fn new(profile: P) -> Self {
        Self {
            profile,
            mode: RuntimeMode::Idle,
        }
    }

    /// The bound profile.
    pub fn profile(&self) -> &P {
        &self.profile
    }

    /// Profile name (delegates to [`ControlProfile::name`]).
    pub fn name(&self) -> &str {
        self.profile.name()
    }

    /// Profile family (delegates to [`ControlProfile::family`]).
    pub fn family(&self) -> ProfileFamily {
        self.profile.family()
    }

    /// Current lifecycle mode.
    #[must_use]
    pub fn mode(&self) -> RuntimeMode {
        self.mode
    }

    /// Whether the runtime is operational (see [`RuntimeMode::is_operational`]).
    #[must_use]
    pub fn is_operational(&self) -> bool {
        self.mode.is_operational()
    }

    /// Whether a transition `from → to` is permitted.
    ///
    /// - [`EStop`](RuntimeMode::EStop) and [`Error`](RuntimeMode::Error) are
    ///   reachable from any mode (fail-safe).
    /// - From `EStop` / `Error` the only operational exit is back to
    ///   [`Idle`](RuntimeMode::Idle).
    /// - The operational modes (`Idle` / `Active` / `Holding`) interchange
    ///   freely — the concrete runtime's domain state is the source of truth.
    const fn allows(from: RuntimeMode, to: RuntimeMode) -> bool {
        use RuntimeMode::{EStop, Error, Idle};
        match (from, to) {
            // Fail-safe states are always reachable; clearing one returns to Idle.
            (_, EStop | Error) | (EStop | Error, Idle) => true,
            // A fail-safe state must be cleared before anything else.
            (EStop | Error, _) => false,
            // Operational modes interchange freely.
            _ => from.is_operational() && to.is_operational(),
        }
    }

    /// Requests a transition to `to`, enforcing [`allows`](Self::allows).
    ///
    /// # Errors
    /// Returns `Err(current_mode)` (unchanged) if the transition is rejected.
    pub fn transition(&mut self, to: RuntimeMode) -> Result<RuntimeMode, RuntimeMode> {
        if Self::allows(self.mode, to) {
            self.mode = to;
            Ok(self.mode)
        } else {
            Err(self.mode)
        }
    }

    /// Forces the runtime into [`RuntimeMode::EStop`]. Always succeeds — an
    /// emergency stop is never refused.
    pub fn emergency_stop(&mut self) {
        self.mode = RuntimeMode::EStop;
    }

    /// Forces the runtime into [`RuntimeMode::Error`]. Always succeeds.
    pub fn fault(&mut self) {
        self.mode = RuntimeMode::Error;
    }

    /// Clears a fault / emergency state back to [`RuntimeMode::Idle`].
    ///
    /// # Errors
    /// Returns `Err(current_mode)` if the runtime is already operational
    /// (nothing to clear).
    pub fn clear(&mut self) -> Result<RuntimeMode, RuntimeMode> {
        match self.mode {
            RuntimeMode::Error | RuntimeMode::EStop => {
                self.mode = RuntimeMode::Idle;
                Ok(self.mode)
            }
            other => Err(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestAttachmentProfile;
    impl ControlProfile for TestAttachmentProfile {
        fn name(&self) -> &'static str {
            "test-attachment"
        }
        fn family(&self) -> ProfileFamily {
            ProfileFamily::Attachment
        }
    }

    fn rt() -> ControlRuntime<TestAttachmentProfile> {
        ControlRuntime::new(TestAttachmentProfile)
    }

    #[test]
    fn starts_idle_and_operational() {
        let r = rt();
        assert_eq!(r.mode(), RuntimeMode::Idle);
        assert!(r.is_operational());
        assert_eq!(r.family(), ProfileFamily::Attachment);
        assert_eq!(r.name(), "test-attachment");
    }

    #[test]
    fn operational_modes_interchange_freely() {
        let mut r = rt();
        assert_eq!(r.transition(RuntimeMode::Active), Ok(RuntimeMode::Active));
        assert_eq!(r.transition(RuntimeMode::Holding), Ok(RuntimeMode::Holding));
        assert_eq!(r.transition(RuntimeMode::Idle), Ok(RuntimeMode::Idle));
        // Idle → Holding directly (e.g. a gripper grabbing from rest).
        assert_eq!(r.transition(RuntimeMode::Holding), Ok(RuntimeMode::Holding));
    }

    #[test]
    fn estop_reachable_from_anywhere_and_latches() {
        let mut r = rt();
        r.transition(RuntimeMode::Holding).unwrap();
        r.emergency_stop();
        assert_eq!(r.mode(), RuntimeMode::EStop);
        // Cannot go operational without clearing first.
        assert_eq!(r.transition(RuntimeMode::Active), Err(RuntimeMode::EStop));
        // Clear returns to Idle.
        assert_eq!(r.clear(), Ok(RuntimeMode::Idle));
        assert!(r.is_operational());
    }

    #[test]
    fn fault_requires_clear_before_work() {
        let mut r = rt();
        r.fault();
        assert_eq!(r.mode(), RuntimeMode::Error);
        assert!(!r.is_operational());
        assert_eq!(r.transition(RuntimeMode::Active), Err(RuntimeMode::Error));
        // EStop is still reachable from Error (fail-safe).
        assert_eq!(r.transition(RuntimeMode::EStop), Ok(RuntimeMode::EStop));
        r.clear().unwrap();
        assert_eq!(r.mode(), RuntimeMode::Idle);
    }

    #[test]
    fn clear_rejected_when_already_operational() {
        let mut r = rt();
        assert_eq!(r.clear(), Err(RuntimeMode::Idle));
    }

    #[test]
    fn runtime_mode_u8_roundtrip_and_failsafe() {
        for m in [
            RuntimeMode::Idle,
            RuntimeMode::Active,
            RuntimeMode::Holding,
            RuntimeMode::Error,
            RuntimeMode::EStop,
        ] {
            assert_eq!(RuntimeMode::from_u8(m.as_u8()), m);
        }
        // Unknown encodings fail safe to EStop, never an operational mode.
        assert_eq!(RuntimeMode::from_u8(255), RuntimeMode::EStop);
        assert!(!RuntimeMode::from_u8(99).is_operational());
    }

    #[test]
    fn display_is_stable() {
        assert_eq!(RuntimeMode::Holding.to_string(), "Holding");
        assert_eq!(RuntimeMode::EStop.to_string(), "EStop");
    }
}
