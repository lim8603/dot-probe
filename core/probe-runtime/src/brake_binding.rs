//! `BrakeBinding` — safety-thread consumer that force-engages a holding /
//! parking brake from the worst-case safety grade.
//!
//! Every safety tick the binding force-engages the [`BrakePort`] brake
//! whenever safety demands a full stop (software E-Stop /
//! [`AlarmGrade::Emergency`] / [`AlarmGrade::Critical`]) and folds any brake
//! transition fault back into the worst-wins alarm grade, so a brake that
//! cannot hold escalates the robot's safety state.
//!
//! # One-way safety override
//!
//! The binding only ever commands [`RequestableBrakeState::Engaged`] — it
//! never commands `Released`. Releasing a holding brake is a motion-control
//! decision (you release in order to move), so the binding leaves the brake
//! untouched whenever safety has no full-stop demand. During a full stop the
//! control loop is itself gated to zero velocity, so safety and motion never
//! fight over the same brake.
//!
//! # Fault escalation
//!
//! After issuing the command the binding inspects the latest telemetry:
//! - [`BrakeProtectionFlags::ENGAGE_TIMEOUT`] — the brake was told to engage
//!   but did not. The robot is relying on a hold it does not have →
//!   [`AlarmGrade::Critical`] (terminal, requires service).
//! - any other brake fault — a stuck-engaged
//!   [`RELEASE_TIMEOUT`](BrakeProtectionFlags::RELEASE_TIMEOUT), a coil /
//!   supply fault, or a snapshot reporting `BrakeState::Fault` — the
//!   vehicle is still held (`Fault` counts as holding) but the brake is
//!   degraded → [`AlarmGrade::Danger`].
//!
//! The escalation is fed forward: a brake fault that raises the grade to
//! `Critical` keeps the engage demand asserted on the next tick, so a failing
//! brake latches the robot into a full stop rather than oscillating.
//!
//! # Power-logic neutrality
//!
//! The binding speaks only the meaning-based [`BrakePort`] command surface
//! (`desired = Engaged`); whether the hardware is spring-engaged
//! (power-to-release) or power-engaged (power-to-engage) is a driver detail
//! it never branches on — consistent with the `BrakePort` contract.

use std::sync::Arc;

use probe_device::brake::{BrakePort, BrakeProtectionFlags, BrakeTelemetry, RequestableBrakeState};
use probe_robot::AlarmGrade;
use probe_robot::alarm::{AlarmCode, codes};

/// Safety-thread brake binding — force-engages a brake on a full-stop
/// condition and reports the escalation grade implied by brake telemetry.
///
/// See the [module docs](self) for the full contract.
pub struct BrakeBinding {
    brake: Arc<dyn BrakePort>,
}

impl BrakeBinding {
    /// Wrap an already-shared brake port.
    #[must_use]
    pub fn new(brake: Arc<dyn BrakePort>) -> Self {
        Self { brake }
    }

    /// Wrap an owned brake port.
    #[must_use]
    pub fn from_port<B: BrakePort + 'static>(brake: B) -> Self {
        Self {
            brake: Arc::new(brake),
        }
    }

    /// Shared handle to the underlying port.
    ///
    /// Used by the safety thread's panic path to force a safe engage even
    /// when the loop unwinds, without taking the binding out of the loop.
    #[must_use]
    pub(crate) fn port(&self) -> Arc<dyn BrakePort> {
        self.brake.clone()
    }

    /// One safety cycle as the safety loop composes it, under catalog grades:
    /// [`escalation`](Self::escalation) folded into `grade` **before**
    /// [`enforce`](Self::enforce), and the escalation's grade returned.
    ///
    /// Folding the escalation in before the engage decision is what makes
    /// the latch real: a brake whose fault raises the grade to `Critical`
    /// keeps the engage demand asserted on the next tick even if the monitor
    /// side is otherwise clear, so a failing brake holds the robot stopped
    /// rather than oscillating.
    #[cfg(test)]
    fn tick(&self, grade: Option<AlarmGrade>, estop: bool) -> Option<AlarmGrade> {
        let escalation = self.escalation().map(|code| code.spec().grade);
        // The grade the engage decision sees = worst of the monitor grade and
        // the brake's own escalation (telemetry reflects the prior outcome).
        let effective = match (grade, escalation) {
            (Some(g), Some(e)) => Some(g.max(e)),
            (g, None) => g,
            (None, e) => e,
        };
        self.enforce(effective, estop);
        escalation
    }

    /// The alarm the brake's latest telemetry raises, if any. The safety loop
    /// folds it into the cycle's alarms before grading them.
    #[must_use]
    pub fn escalation(&self) -> Option<AlarmCode> {
        self.brake.latest_telemetry().and_then(fault_escalation)
    }

    /// Force-engages every brake when `grade` or `estop` demands a full stop.
    pub fn enforce(&self, grade: Option<AlarmGrade>, estop: bool) {
        if engage_demanded(grade, estop) {
            engage_all(self.brake.as_ref());
        }
    }
}

impl std::fmt::Debug for BrakeBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrakeBinding")
            .field("device_id", &self.brake.device_id())
            .field("supported_ids", &self.brake.supported_ids())
            .finish()
    }
}

/// `true` when safety demands the brake be held — software E-Stop or a
/// full-stop alarm grade ([`AlarmGrade::is_full_stop`] → `Emergency` /
/// `Critical`). Operational grades (`Caution` / `Warning` / `Danger`) and a
/// clear grade leave the brake to motion control.
#[must_use]
fn engage_demanded(grade: Option<AlarmGrade>, estop: bool) -> bool {
    estop || grade.is_some_and(AlarmGrade::is_full_stop)
}

/// Assert `desired = Engaged` on every brake in the bank.
///
/// Idempotent — safe to call every tick. A bank with no addressable brakes
/// (`StubBrakeNone`) has an empty `supported_ids` and is a no-op.
pub(crate) fn engage_all(brake: &dyn BrakePort) {
    for &id in brake.supported_ids() {
        if let Err(e) = brake.set_desired_state(id, RequestableBrakeState::Engaged) {
            tracing::warn!("BrakeBinding: failed to engage brake {id}: {e}");
        }
    }
}

/// Map the latest brake telemetry to an escalation grade — see
/// [module docs](self#fault-escalation).
#[must_use]
fn fault_escalation(telemetry: &BrakeTelemetry) -> Option<AlarmCode> {
    // A brake told to engage that did not engage is the worst case — the
    // robot is relying on a hold it does not have.
    if telemetry
        .protection_flags
        .contains(BrakeProtectionFlags::ENGAGE_TIMEOUT)
    {
        return Some(codes::BRAKE_ENGAGE_TIMEOUT);
    }
    // Any other fault — stuck-engaged release timeout, coil / supply fault,
    // or a snapshot reporting Fault — is degraded-but-holding.
    let any_snapshot_fault = telemetry.snapshots.iter().any(|s| s.state.is_fault());
    if telemetry.protection_flags.has_any_fault() || any_snapshot_fault {
        return Some(codes::BRAKE_FAULT);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::brake::{BrakeCapability, BrakeId, BrakeState, StubBrake, StubBrakeNone};

    fn ids() -> [BrakeId; 2] {
        [BrakeId::DriveAxleFront, BrakeId::Parking]
    }

    fn stub_with_idle_frame() -> StubBrake {
        let mut stub = StubBrake::new("brake_main", BrakeCapability::empty(), ids().to_vec(), 50.0);
        let frame = StubBrake::idle_frame(BrakeCapability::empty(), &ids(), 0);
        stub.try_set_telemetry(frame).unwrap();
        stub
    }

    // ── engage_demanded ───────────────────────────────────────────────

    #[test]
    fn engage_demanded_on_estop_regardless_of_grade() {
        assert!(engage_demanded(None, true));
        assert!(engage_demanded(Some(AlarmGrade::Caution), true));
        assert!(engage_demanded(Some(AlarmGrade::Critical), true));
    }

    #[test]
    fn engage_demanded_on_full_stop_grades_only() {
        assert!(engage_demanded(Some(AlarmGrade::Emergency), false));
        assert!(engage_demanded(Some(AlarmGrade::Critical), false));
        // Operational grades do not demand the brake.
        assert!(!engage_demanded(Some(AlarmGrade::Caution), false));
        assert!(!engage_demanded(Some(AlarmGrade::Warning), false));
        assert!(!engage_demanded(Some(AlarmGrade::Danger), false));
        assert!(!engage_demanded(None, false));
    }

    // ── tick: command behaviour ───────────────────────────────────────

    #[test]
    fn tick_engages_all_brakes_on_emergency() {
        let binding = BrakeBinding::from_port(stub_with_idle_frame());
        let esc = binding.tick(Some(AlarmGrade::Emergency), false);
        assert_eq!(esc, None, "idle frame reports no fault");
        for id in ids() {
            assert_eq!(
                binding.brake.desired_state(id),
                Some(RequestableBrakeState::Engaged),
            );
        }
    }

    #[test]
    fn tick_does_not_command_when_operational() {
        let binding = BrakeBinding::from_port(stub_with_idle_frame());
        let esc = binding.tick(Some(AlarmGrade::Warning), false);
        assert_eq!(esc, None);
        // No desired state was ever asserted — left to motion control.
        for id in ids() {
            assert_eq!(binding.brake.desired_state(id), None);
        }
    }

    #[test]
    fn tick_engages_on_software_estop() {
        let binding = BrakeBinding::from_port(stub_with_idle_frame());
        binding.tick(None, true);
        assert_eq!(
            binding.brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
        );
    }

    #[test]
    fn tick_is_idempotent_across_repeated_calls() {
        let binding = BrakeBinding::from_port(stub_with_idle_frame());
        for _ in 0..5 {
            binding.tick(Some(AlarmGrade::Critical), false);
        }
        assert_eq!(
            binding.brake.desired_state(BrakeId::DriveAxleFront),
            Some(RequestableBrakeState::Engaged),
        );
    }

    #[test]
    fn tick_on_empty_bank_is_noop() {
        let binding = BrakeBinding::from_port(StubBrakeNone::new("no_brakes"));
        // Must not panic or escalate on a vehicle with no brakes.
        assert_eq!(binding.tick(Some(AlarmGrade::Emergency), true), None);
    }

    // ── fault escalation ──────────────────────────────────────────────

    #[test]
    fn engage_timeout_escalates_to_critical() {
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(BrakeProtectionFlags::ENGAGE_TIMEOUT)
            .unwrap();
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(
            binding.tick(Some(AlarmGrade::Emergency), false),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn engage_timeout_latches_engage_without_monitor_demand() {
        // Healthy pack, no E-Stop (grade None), but the brake reports
        // ENGAGE_TIMEOUT → Critical. The escalation must fold into the engage
        // decision so the brake is (re-)commanded engaged, not left alone.
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(BrakeProtectionFlags::ENGAGE_TIMEOUT)
            .unwrap();
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(binding.tick(None, false), Some(AlarmGrade::Critical));
        for id in ids() {
            assert_eq!(
                binding.brake.desired_state(id),
                Some(RequestableBrakeState::Engaged),
                "Critical escalation must keep engage asserted",
            );
        }
    }

    #[test]
    fn release_timeout_danger_does_not_demand_engage() {
        // Danger is operational (not full-stop): a stuck-engaged brake should
        // not, on its own, trigger an engage command.
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(BrakeProtectionFlags::RELEASE_TIMEOUT)
            .unwrap();
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(binding.tick(None, false), Some(AlarmGrade::Danger));
        for id in ids() {
            assert_eq!(binding.brake.desired_state(id), None);
        }
    }

    #[test]
    fn release_timeout_escalates_to_danger() {
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(BrakeProtectionFlags::RELEASE_TIMEOUT)
            .unwrap();
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(binding.tick(None, false), Some(AlarmGrade::Danger),);
    }

    #[test]
    fn snapshot_fault_state_escalates_to_danger() {
        let mut stub = stub_with_idle_frame();
        stub.force_state(BrakeId::Parking, BrakeState::Fault)
            .unwrap();
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(binding.tick(None, false), Some(AlarmGrade::Danger));
    }

    #[test]
    fn engage_timeout_outranks_other_faults() {
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(
            BrakeProtectionFlags::ENGAGE_TIMEOUT | BrakeProtectionFlags::RELEASE_TIMEOUT,
        )
        .unwrap();
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(binding.tick(None, false), Some(AlarmGrade::Critical));
    }

    #[test]
    fn no_telemetry_yields_no_escalation() {
        // Stub with no cached telemetry frame.
        let stub = StubBrake::new("brake_main", BrakeCapability::empty(), ids().to_vec(), 50.0);
        let binding = BrakeBinding::from_port(stub);
        assert_eq!(binding.tick(Some(AlarmGrade::Emergency), false), None);
    }

    #[test]
    fn debug_includes_device_id() {
        let binding = BrakeBinding::from_port(stub_with_idle_frame());
        let s = format!("{binding:?}");
        assert!(s.contains("brake_main"));
    }
}
