//! The safety brake: safety and motion control decide, the brake's device thread
//! commands.
//!
//! Every safety cycle the loop asks for the brake to be held whenever safety
//! demands a full stop (software E-Stop / [`AlarmGrade::Emergency`] /
//! [`AlarmGrade::Critical`]) and folds the brake's own fault into the cycle's
//! alarms before grading, so a brake that cannot hold escalates the robot's
//! safety state. Every control tick motion control asks for the brake released
//! while the robot drives and held while it stands. The brake's device thread
//! (`cycle`) reads both after every read, stages the state for the next write,
//! and publishes the fault and whether the brake is released, as its telemetry
//! reports them. The driver belongs to that thread alone, so neither loop locks
//! nor waits on it.
//!
//! # Who wins
//!
//! A hold demand from safety always wins: the brake is released only when motion
//! control asks for it and safety does not demand a hold, and held otherwise. The
//! robot drives only once the brake reports released, so it never drives against
//! a held brake. See ADR-079.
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

/// The brake's device thread across its cycles: what it had written before each
/// read, so a reading counts only as the answer to what was asked before it.
///
/// The thread reads, writes, then hands over: at a hand-over the state the driver
/// holds is the one the write just done sent, after the read; the one it held at
/// the hand-over before went out before that read. A cycle that fails hands
/// nothing over, and a lost link asks the driver for a hold directly, so the
/// driver's own word is the one to go by. See ADR-108.
#[derive(Debug, Default)]
pub(crate) struct BrakeDevice {
    /// The state written before the read just done; `None` before any.
    before_read: Option<RequestableBrakeState>,
}

impl BrakeDevice {
    /// One brake device cycle, after a good read and write: publish the fault, and
    /// whether every brake is released and held, and stage the state for the next
    /// write. Returns whether every brake reads released, `None` with no reading or
    /// no brakes. `Released` only when motion control asks for it and neither safety
    /// demands a hold nor the process is shutting down; `Engaged` otherwise, so a
    /// standing robot is held. The device thread writes once more after shutdown,
    /// so the vehicle is left held.
    ///
    /// The brakes count as released only on a reading taken after a release was
    /// written, with no hold written since and a release still asked for: a reading
    /// taken before shows the brake as it was, a hold on its way out is about to
    /// change it, and once a hold is decided the robot must not drive on whatever
    /// the brake last said. They count as held the same way, by a hold. Faults count
    /// at once: the brake raises them of its own accord.
    ///
    /// Safety grades every cycle from its sources and never latches, so after a
    /// reset a cause that is still there demands the hold again on the first cycle;
    /// the brake is never released in between. See ADR-079.
    pub(crate) fn cycle<B: BrakePort + ?Sized>(
        &mut self,
        brake: &mut B,
        inputs: &SafetyInputs,
        shutdown: &ShutdownSignal,
    ) -> Option<bool> {
        let just_written = brake
            .supported_ids()
            .first()
            .and_then(|&id| brake.desired_state(id));
        let before_read = std::mem::replace(&mut self.before_read, just_written);
        let release = (inputs.brake_release_wanted() || inputs.brake_test_release_asked())
            && inputs.run_permitted()
            && !shutdown.is_triggered();
        let asked = if release {
            RequestableBrakeState::Released
        } else {
            RequestableBrakeState::Engaged
        };
        // The reading answers `asked` alone: written before it, nothing else since.
        let answers = before_read == Some(asked) && just_written == Some(asked);
        let telemetry = brake.latest_telemetry();
        let read = telemetry
            .filter(|_| !brake.supported_ids().is_empty())
            .map(all_released);
        inputs.store_brake_fault(telemetry.map_or(BrakeFault::None, fault_of));
        inputs.store_brake_held(!release && answers && telemetry.is_some_and(held_by_switches));
        // A bank with no brakes declares there is nothing to hold, and sends no telemetry.
        inputs.store_brakes_released(
            brake.supported_ids().is_empty()
                || (release && answers && telemetry.is_some_and(all_released)),
        );
        command_all(brake, asked);
        read
    }
}

/// The brake on a fieldbus: slave `index` doing the brake device thread's work.
pub(crate) fn bus_slave<S>(
    index: usize,
    slave: S,
    inputs: std::sync::Arc<SafetyInputs>,
    shutdown: ShutdownSignal,
    tally: std::sync::Arc<crate::tally::Tally>,
) -> crate::fieldbus::SlaveBinding
where
    S: probe_device::BusSlave + BrakePort + Send + 'static,
{
    let held = inputs.clone();
    let mut engaging = crate::tally::BrakeCycles::default();
    let lost = engaging.lost();
    let mut device = BrakeDevice::default();
    crate::fieldbus::SlaveBinding::holding(
        index,
        codes::BRAKE_CONTROLLER_COMM_LOSS,
        slave,
        move |brake: &mut S| engaging.see(&tally, device.cycle(brake, &inputs, &shutdown)),
        move |brake: &mut S| {
            lost.mark();
            hold(brake, &held);
        },
    )
}

/// A brake whose state is unknown: told to hold, and not reported released, so the
/// robot does not drive on it.
fn hold<B: BrakePort + ?Sized>(brake: &mut B, inputs: &SafetyInputs) {
    inputs.store_brakes_released(false);
    command_all(brake, RequestableBrakeState::Engaged);
}

/// Asserts `state` on every brake in the bank.
///
/// Idempotent — safe to call every cycle. A bank with no addressable brakes
/// (`StubBrakeNone`) has an empty `supported_ids` and is a no-op.
fn command_all<B: BrakePort + ?Sized>(brake: &mut B, state: RequestableBrakeState) {
    for i in 0..brake.supported_ids().len() {
        let id = brake.supported_ids()[i];
        if let Err(e) = brake.set_desired_state(id, state) {
            tracing::warn!("brake: failed to set brake {id} to {state:?}: {e}");
        }
    }
}

/// Whether every brake in the frame reports engaged, by its state and by its release
/// switch: the hold a start-up check can trust. A frame of no brakes holds nothing.
fn held_by_switches(telemetry: &BrakeTelemetry) -> bool {
    !telemetry.snapshots.is_empty()
        && telemetry.snapshots.iter().all(|s| {
            s.state == probe_device::brake::BrakeState::Engaged
                && s.release_switch_feedback == Some(false)
        })
}

/// Whether every brake in the frame reports released.
fn all_released(telemetry: &BrakeTelemetry) -> bool {
    telemetry.snapshots.iter().all(|s| s.state.is_free())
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
        let mut brake_device = BrakeDevice::default();
        let inputs = inputs();
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        inputs.brake_fault()
    }

    /// A frame holds by its switches only when every brake is engaged and its release
    /// switch says so.
    #[test]
    fn only_engaged_brakes_whose_switches_say_so_hold() {
        use probe_device::brake::BrakeCapability;
        let frame = |state: BrakeState, switch: Option<bool>| {
            let mut frame =
                StubBrake::idle_frame(BrakeCapability::RELEASE_SWITCH_FEEDBACK, &ids(), 0);
            for snapshot in &mut frame.snapshots {
                snapshot.state = state;
                snapshot.release_switch_feedback = switch;
            }
            frame
        };
        assert!(held_by_switches(&frame(BrakeState::Engaged, Some(false))));
        assert!(!held_by_switches(&frame(BrakeState::Engaged, Some(true))));
        assert!(!held_by_switches(&frame(BrakeState::Engaged, None)));
        assert!(!held_by_switches(&frame(BrakeState::Released, Some(false))));
        let mut one_off = frame(BrakeState::Engaged, Some(false));
        one_off.snapshots[1].release_switch_feedback = Some(true);
        assert!(!held_by_switches(&one_off), "every brake");
        let mut none = frame(BrakeState::Engaged, Some(false));
        none.snapshots.clear();
        assert!(!held_by_switches(&none), "no brake holds nothing");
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
        let mut brake_device = BrakeDevice::default();
        let mut stub = stub_with_idle_frame();
        let inputs = inputs();
        inputs.decide_full_stop(true, inputs.estop_clears());
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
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
    fn standing_holds_the_brake_and_driving_releases_it() {
        let mut brake_device = BrakeDevice::default();
        let mut stub = stub_with_idle_frame();
        let inputs = inputs();
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        for id in ids() {
            assert_eq!(stub.desired_state(id), Some(RequestableBrakeState::Engaged));
        }
        inputs.want_brake_released(true);
        inputs.decide_full_stop(false, inputs.estop_clears());
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        for id in ids() {
            assert_eq!(
                stub.desired_state(id),
                Some(RequestableBrakeState::Released)
            );
        }
    }

    #[test]
    fn a_safety_decision_from_before_a_reset_grants_no_release() {
        let mut brake_device = BrakeDevice::default();
        let mut brake = stub_with_idle_frame();
        let inputs = inputs();
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.request_estop();
        inputs.clear_estop();
        inputs.want_brake_released(true);
        brake_device.cycle(&mut brake, &inputs, &ShutdownSignal::new());
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
            "an old safety decision cannot grant a post-clear release"
        );

        // A cycle that graded the robot after the clear finds the cause still there:
        // the brake holds, and the cause going away later does not release it.
        inputs.decide_full_stop(true, inputs.estop_clears());
        brake_device.cycle(&mut brake, &inputs, &ShutdownSignal::new());
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged)
        );
        inputs.decide_full_stop(false, inputs.estop_clears());
        brake_device.cycle(&mut brake, &inputs, &ShutdownSignal::new());
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
            "a reset while the cause stood lifts nothing"
        );

        // Another reset, with the cause gone: the next cycle releases.
        inputs.clear_estop();
        inputs.decide_full_stop(false, inputs.estop_clears());
        brake_device.cycle(&mut brake, &inputs, &ShutdownSignal::new());
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Released)
        );
    }

    #[test]
    fn no_release_before_the_first_safety_cycle() {
        let mut brake_device = BrakeDevice::default();
        let mut brake = stub_with_idle_frame();
        let inputs = inputs();
        inputs.want_brake_released(true);
        brake_device.cycle(&mut brake, &inputs, &ShutdownSignal::new());
        assert_eq!(
            brake.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged)
        );
    }

    #[test]
    fn a_hold_demand_or_shutdown_wins_over_a_release() {
        let mut brake_device = BrakeDevice::default();
        let mut stub = stub_with_idle_frame();
        let inputs = inputs();
        inputs.want_brake_released(true);
        inputs.decide_full_stop(true, inputs.estop_clears());
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        assert_eq!(
            stub.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged)
        );

        inputs.decide_full_stop(false, inputs.estop_clears());
        let shutdown = ShutdownSignal::new();
        shutdown.trigger();
        brake_device.cycle(&mut stub, &inputs, &shutdown);
        assert_eq!(
            stub.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged)
        );
    }

    #[test]
    fn the_released_report_follows_the_telemetry() {
        let mut brake_device = BrakeDevice::default();
        let inputs = inputs();
        assert_eq!(inputs.brake_report(), None, "no brake device");
        assert!(inputs.fit_brake());

        inputs.want_brake_released(true);
        inputs.decide_full_stop(false, inputs.estop_clears());
        let mut stub = StubBrake::new("brake_main", BrakeCapability::empty(), ids().to_vec(), 50.0);
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        assert_eq!(inputs.brake_report(), Some(false), "no telemetry yet");

        let mut frame = StubBrake::idle_frame(BrakeCapability::empty(), &ids(), 0);
        stub.try_set_telemetry(frame.clone()).unwrap();
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        assert_eq!(inputs.brake_report(), Some(false), "engaged");

        frame.timestamp_ms = 1;
        frame.snapshots[0].state = BrakeState::Released;
        stub.try_set_telemetry(frame.clone()).unwrap();
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        assert_eq!(inputs.brake_report(), Some(false), "one of two still held");

        frame.timestamp_ms = 2;
        frame.snapshots[1].state = BrakeState::Released;
        stub.try_set_telemetry(frame).unwrap();
        brake_device.cycle(&mut stub, &inputs, &ShutdownSignal::new());
        assert_eq!(inputs.brake_report(), Some(true));

        let mut empty = StubBrakeNone::new("no_brakes");
        brake_device.cycle(&mut empty, &inputs, &ShutdownSignal::new());
        assert_eq!(
            inputs.brake_report(),
            Some(true),
            "an empty bank holds nothing"
        );
    }

    /// A release counts only on a reading taken after it was written with no hold
    /// written since: a stop that is over at once still leaves its hold on the wire,
    /// and the brake read before shows it as it was. See ADR-108.
    #[test]
    fn a_short_stop_reads_released_only_once_the_release_after_it_has_been_answered() {
        let mut brake_device = BrakeDevice::default();
        let inputs = inputs();
        assert!(inputs.fit_brake());
        inputs.decide_full_stop(false, inputs.estop_clears());
        inputs.want_brake_released(true);
        let mut stub = stub_with_idle_frame();
        let mut released = StubBrake::idle_frame(BrakeCapability::empty(), &ids(), 1);
        for snapshot in &mut released.snapshots {
            snapshot.state = BrakeState::Released;
        }
        stub.try_set_telemetry(released).unwrap();
        let mut cycle = |stub: &mut StubBrake| {
            brake_device.cycle(stub, &inputs, &ShutdownSignal::new());
            inputs.brake_report()
        };
        cycle(&mut stub);
        cycle(&mut stub);
        assert_eq!(cycle(&mut stub), Some(true), "released, answered");

        inputs.want_brake_released(false);
        assert_eq!(cycle(&mut stub), Some(false), "a hold is decided");
        inputs.want_brake_released(true);
        assert_eq!(cycle(&mut stub), Some(false), "the hold is on its way out");
        assert_eq!(
            cycle(&mut stub),
            Some(false),
            "read after the hold went out"
        );
        assert_eq!(cycle(&mut stub), Some(true), "read after the release again");
    }

    /// A hold counts only on a reading taken after it was written: a release cut
    /// short leaves the brakes reading held from before it, which says nothing of
    /// whether they engage again. See ADR-108.
    #[test]
    fn the_brakes_read_held_only_on_a_reading_after_the_hold_went_out() {
        let mut brake_device = BrakeDevice::default();
        let inputs = inputs();
        inputs.decide_full_stop(false, inputs.estop_clears());
        let caps = BrakeCapability::RELEASE_SWITCH_FEEDBACK;
        let mut stub = StubBrake::new("brake_main", caps, ids().to_vec(), 50.0);
        stub.try_set_telemetry(StubBrake::idle_frame(caps, &ids(), 0))
            .unwrap();
        let mut cycle = |stub: &mut StubBrake| {
            brake_device.cycle(stub, &inputs, &ShutdownSignal::new());
            inputs.brake_held()
        };
        cycle(&mut stub);
        cycle(&mut stub);
        assert!(cycle(&mut stub), "held, answered");

        inputs.want_brake_released(true);
        assert!(!cycle(&mut stub), "a release is decided");
        inputs.want_brake_released(false);
        assert!(!cycle(&mut stub), "the release is on its way out");
        assert!(!cycle(&mut stub), "read after the release went out");
        assert!(cycle(&mut stub), "read after the hold again");
    }

    #[test]
    fn shutdown_engages_without_a_demand() {
        let mut brake_device = BrakeDevice::default();
        let mut stub = stub_with_idle_frame();
        let shutdown = ShutdownSignal::new();
        shutdown.trigger();
        brake_device.cycle(&mut stub, &inputs(), &shutdown);
        assert_eq!(
            stub.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Engaged),
        );
    }

    #[test]
    fn an_empty_bank_is_a_noop() {
        let mut brake_device = BrakeDevice::default();
        let mut brake = StubBrakeNone::new("no_brakes");
        let inputs = inputs();
        inputs.decide_full_stop(true, inputs.estop_clears());
        // Must not panic or report a fault on a vehicle with no brakes.
        brake_device.cycle(&mut brake, &inputs, &ShutdownSignal::new());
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
