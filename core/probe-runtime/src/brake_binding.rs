//! The safety brake: the safety loop decides, the brake's device thread commands.
//!
//! Every safety cycle the loop asks for the brake to be held whenever safety
//! demands a full stop (software E-Stop / [`AlarmGrade::Emergency`] /
//! [`AlarmGrade::Critical`]) and folds the brake's own fault into the cycle's
//! alarms before grading, so a brake that cannot hold escalates the robot's
//! safety state. The brake's device thread ([`cycle`]) reads that demand after
//! every read, stages the engage for the next write, and publishes the fault its
//! telemetry reports. The driver belongs to that thread alone, so the safety
//! loop neither locks nor waits on it.
//!
//! # One-way safety override
//!
//! Safety only ever commands [`RequestableBrakeState::Engaged`] — it never
//! commands `Released`. Releasing a holding brake is a motion-control decision
//! (you release in order to move), so the brake is left untouched whenever
//! safety has no full-stop demand. During a full stop the control loop is
//! itself gated to zero velocity, so safety and motion never fight over the
//! same brake.
//!
//! # Fault escalation
//!
//! The device thread classifies the latest telemetry:
//! - [`BrakeProtectionFlags::ENGAGE_TIMEOUT`] — the brake was told to engage
//!   but did not. The robot is relying on a hold it does not have →
//!   `BRAKE_ENGAGE_TIMEOUT` ([`AlarmGrade::Critical`], terminal, requires service).
//! - any other brake fault — a stuck-engaged
//!   [`RELEASE_TIMEOUT`](BrakeProtectionFlags::RELEASE_TIMEOUT), a coil /
//!   supply fault, or a snapshot reporting `BrakeState::Fault` — the
//!   vehicle is still held (`Fault` counts as holding) but the brake is
//!   degraded → `BRAKE_FAULT` ([`AlarmGrade::Danger`]).
//!
//! The escalation is fed forward: a brake fault that raises the grade to
//! `Critical` keeps the engage demand asserted on the next cycle, so a failing
//! brake latches the robot into a full stop rather than oscillating.
//!
//! # Power-logic neutrality
//!
//! Only the meaning-based [`BrakePort`] command surface is spoken
//! (`desired = Engaged`); whether the hardware is spring-engaged
//! (power-to-release) or power-engaged (power-to-engage) is a driver detail
//! never branched on — consistent with the `BrakePort` contract.

use probe_device::brake::{BrakePort, BrakeProtectionFlags, BrakeTelemetry, RequestableBrakeState};
use probe_robot::AlarmGrade;
use probe_robot::alarm::{AlarmCode, codes};

use crate::safety_thread::SafetyInputs;
use crate::thread::ShutdownSignal;

/// What the brake's telemetry says about its hold, as the device thread publishes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrakeFault {
    /// No fault reported, or no telemetry yet.
    None,
    /// Faulted but still holding.
    Degraded,
    /// Told to engage and did not.
    EngageTimeout,
}

impl BrakeFault {
    /// The alarm this fault raises.
    #[must_use]
    pub(crate) fn code(self) -> Option<AlarmCode> {
        match self {
            Self::None => None,
            Self::Degraded => Some(codes::BRAKE_FAULT),
            Self::EngageTimeout => Some(codes::BRAKE_ENGAGE_TIMEOUT),
        }
    }

    pub(crate) fn encode(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Degraded => 1,
            Self::EngageTimeout => 2,
        }
    }

    pub(crate) fn decode(value: u8) -> Self {
        match value {
            0 => Self::None,
            1 => Self::Degraded,
            _ => Self::EngageTimeout,
        }
    }
}

/// `true` when safety demands the brake be held — software E-Stop or a
/// full-stop alarm grade ([`AlarmGrade::is_full_stop`] → `Emergency` /
/// `Critical`). Operational grades (`Caution` / `Warning` / `Danger`) and a
/// clear grade leave the brake to motion control.
#[must_use]
pub(crate) fn engage_demanded(grade: Option<AlarmGrade>, estop: bool) -> bool {
    estop || grade.is_some_and(AlarmGrade::is_full_stop)
}

/// One brake device cycle, after a good read and write: publish the fault the
/// telemetry reports and, when safety demands a hold or the process is shutting
/// down, stage `Engaged` for the next write. The device thread writes once more
/// after shutdown, so the vehicle is left held.
pub(crate) fn cycle<B: BrakePort + ?Sized>(
    brake: &mut B,
    inputs: &SafetyInputs,
    shutdown: &ShutdownSignal,
) {
    inputs.store_brake_fault(brake.latest_telemetry().map_or(BrakeFault::None, fault_of));
    if inputs.brake_hold_demanded() || shutdown.is_triggered() {
        engage_all(brake);
    }
}

/// Assert `desired = Engaged` on every brake in the bank.
///
/// Idempotent — safe to call every cycle. A bank with no addressable brakes
/// (`StubBrakeNone`) has an empty `supported_ids` and is a no-op.
fn engage_all<B: BrakePort + ?Sized>(brake: &mut B) {
    for i in 0..brake.supported_ids().len() {
        let id = brake.supported_ids()[i];
        if let Err(e) = brake.set_desired_state(id, RequestableBrakeState::Engaged) {
            tracing::warn!("brake: failed to engage brake {id}: {e}");
        }
    }
}

/// Classify the latest brake telemetry — see [module docs](self#fault-escalation).
#[must_use]
fn fault_of(telemetry: &BrakeTelemetry) -> BrakeFault {
    // A brake told to engage that did not engage is the worst case — the
    // robot is relying on a hold it does not have.
    if telemetry
        .protection_flags
        .contains(BrakeProtectionFlags::ENGAGE_TIMEOUT)
    {
        return BrakeFault::EngageTimeout;
    }
    // Any other fault — stuck-engaged release timeout, coil / supply fault,
    // or a snapshot reporting Fault — is degraded-but-holding.
    let any_snapshot_fault = telemetry.snapshots.iter().any(|s| s.state.is_fault());
    if telemetry.protection_flags.has_any_fault() || any_snapshot_fault {
        return BrakeFault::Degraded;
    }
    BrakeFault::None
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

    fn inputs() -> SafetyInputs {
        SafetyInputs::new(1.0).0
    }

    /// The fault one cycle publishes for `stub`, with no hold demanded.
    fn published_fault(mut stub: StubBrake) -> BrakeFault {
        let inputs = inputs();
        cycle(&mut stub, &inputs, &ShutdownSignal::new());
        inputs.brake_fault()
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

    // ── cycle: command behaviour ──────────────────────────────────────

    #[test]
    fn a_demanded_hold_engages_every_brake() {
        let mut stub = stub_with_idle_frame();
        let inputs = inputs();
        inputs.demand_brake_hold(true);
        cycle(&mut stub, &inputs, &ShutdownSignal::new());
        for id in ids() {
            assert_eq!(stub.desired_state(id), Some(RequestableBrakeState::Engaged));
        }
        assert_eq!(
            inputs.brake_fault(),
            BrakeFault::None,
            "idle frame reports no fault"
        );
    }

    #[test]
    fn no_demand_leaves_the_brake_to_motion_control() {
        let mut stub = stub_with_idle_frame();
        let inputs = inputs();
        inputs.demand_brake_hold(false);
        cycle(&mut stub, &inputs, &ShutdownSignal::new());
        for id in ids() {
            assert_eq!(stub.desired_state(id), None);
        }
    }

    #[test]
    fn shutdown_engages_without_a_demand() {
        let mut stub = stub_with_idle_frame();
        let shutdown = ShutdownSignal::new();
        shutdown.trigger();
        cycle(&mut stub, &inputs(), &shutdown);
        assert_eq!(
            stub.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
        );
    }

    #[test]
    fn an_empty_bank_is_a_noop() {
        let mut brake = StubBrakeNone::new("no_brakes");
        let inputs = inputs();
        inputs.demand_brake_hold(true);
        // Must not panic or report a fault on a vehicle with no brakes.
        cycle(&mut brake, &inputs, &ShutdownSignal::new());
        assert_eq!(inputs.brake_fault(), BrakeFault::None);
    }

    // ── fault classification ──────────────────────────────────────────

    #[test]
    fn engage_timeout_raises_the_critical_code() {
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(BrakeProtectionFlags::ENGAGE_TIMEOUT)
            .unwrap();
        let fault = published_fault(stub);
        assert_eq!(fault, BrakeFault::EngageTimeout);
        assert_eq!(fault.code(), Some(codes::BRAKE_ENGAGE_TIMEOUT));
        assert_eq!(
            fault.code().map(|c| c.spec().grade),
            Some(AlarmGrade::Critical)
        );
    }

    #[test]
    fn release_timeout_is_degraded() {
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(BrakeProtectionFlags::RELEASE_TIMEOUT)
            .unwrap();
        let fault = published_fault(stub);
        assert_eq!(fault, BrakeFault::Degraded);
        assert_eq!(
            fault.code().map(|c| c.spec().grade),
            Some(AlarmGrade::Danger)
        );
    }

    #[test]
    fn snapshot_fault_state_is_degraded() {
        let mut stub = stub_with_idle_frame();
        stub.force_state(BrakeId::Parking, BrakeState::Fault)
            .unwrap();
        assert_eq!(published_fault(stub), BrakeFault::Degraded);
    }

    #[test]
    fn engage_timeout_outranks_other_faults() {
        let mut stub = stub_with_idle_frame();
        stub.inject_fault(
            BrakeProtectionFlags::ENGAGE_TIMEOUT | BrakeProtectionFlags::RELEASE_TIMEOUT,
        )
        .unwrap();
        assert_eq!(published_fault(stub), BrakeFault::EngageTimeout);
    }

    #[test]
    fn no_telemetry_reports_no_fault() {
        let stub = StubBrake::new("brake_main", BrakeCapability::empty(), ids().to_vec(), 50.0);
        assert_eq!(published_fault(stub), BrakeFault::None);
    }

    #[test]
    fn the_fault_round_trips_through_its_encoding() {
        for fault in [
            BrakeFault::None,
            BrakeFault::Degraded,
            BrakeFault::EngageTimeout,
        ] {
            assert_eq!(BrakeFault::decode(fault.encode()), fault);
        }
    }
}
