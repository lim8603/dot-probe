//! Cross-crate integration tests for the TASK-103 safety pipeline.
//!
//! Drives [`SafetyThread`](probe_runtime::safety_thread) end-to-end via
//! the [`SafetyInputs`](probe_runtime::safety_thread::SafetyInputs)
//! snapshot channels, and verifies that the assembled
//! [`AlarmGrade`](probe_robot::AlarmGrade) /
//! [`HealthDemand`](probe_robot::HealthDemand) /
//! [`MotionEnvelope`](probe_robot::MotionEnvelope) outputs match the
//! per-scenario spec in `.cowork/04_implementation/tasks/TASK-103.md`
//! (Phase H).
//!
//! The four scenarios cover the essence decisions from session #032:
//!
//! 1. **Battery drain** — a descending `SoC` ladder drives the safety
//!    grade, the [`PowerEnvelope`](probe_robot::PowerEnvelope) derate,
//!    and the [`ChargeDemand`](probe_robot::ChargeDemand) to tighten
//!    together on the same tick.
//! 2. **Charge stagnation** — five minutes of `Charging` at flat `SoC`
//!    trip [`ChargeProgressMonitor`](probe_robot::ChargeProgressMonitor)
//!    and surface [`ServiceDemand::ChargerNotProgressing`], without
//!    any spillover onto the charge or thermal axes.
//! 3. **Charge contactor conducting** — the interlock rule forces
//!    `Emergency` regardless of battery health, and the interlock stays
//!    on the `AlarmGrade` path (the [`HealthDemand`] axes stay clean).
//! 4. **Thermal runaway flag** — the `THERMAL_RUNAWAY` protection flag
//!    elevates to `Critical` and routes cleanly onto
//!    [`ThermalDemand::Evacuate`] without contaminating
//!    [`ServiceDemand`].
//!
//! # Time source
//!
//! [`ChargeProgressMonitor::update`](probe_robot::ChargeProgressMonitor::update)
//! treats [`BatteryStatus::timestamp_ms`] as its "now" source, so the
//! five-minute stagnation window is exercised by advancing the
//! published snapshot's timestamp field rather than sleeping. This
//! keeps the suite deterministic and fast while using the production
//! default config (300 000 ms stagnation window, 30 000 ms no-current
//! window).

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use probe_device::bms::{BmsProtectionFlags, ChargeState};
use probe_device::contactor::ContactorState;
use probe_robot::snapshot::{BatteryStatus, ContactorBankStatus};
use probe_robot::{AlarmGrade, ChargeDemand, HealthDemand, ServiceDemand, ThermalDemand};
use probe_runtime::safety_thread::{SafetyInputs, SafetyThreadConfig, SafetyThreadHandle, spawn};
use probe_runtime::thread::ShutdownSignal;

/// Overall safety-loop convergence budget. Each scenario gives the 10 ms
/// safety loop enough headroom to pick up a fresh snapshot, run the
/// three monitors, publish the new grade / envelope / demand, and for
/// the assertion to observe the change — ~20× the loop period absorbs
/// CI scheduler jitter without slowing the suite meaningfully.
const CONVERGE_TIMEOUT: Duration = Duration::from_millis(200);

/// Poll cadence for [`wait_until`]. At 2 ms we sample ~5 times per
/// safety-loop period (10 ms) so we never miss a transition, and under
/// load the scheduler still has room to progress.
const POLL_INTERVAL: Duration = Duration::from_millis(2);

/// Settlement window used when a scenario needs the safety loop to
/// observe an input frame that produces no externally-visible signal
/// change on its own (e.g. entering the charge-progress tracker's
/// `Tracking` state). Three safety-loop periods is more headroom than
/// CI scheduling typically needs; using it sparingly avoids turning
/// every scenario into a fixed-sleep test.
const TRACKER_SEED_SETTLEMENT: Duration = Duration::from_millis(30);

/// Test harness bundling a spawned safety thread with its shutdown
/// signal. Dropping the rig triggers shutdown and joins the thread, so
/// tests never leak the background thread — even when an assertion
/// panics mid-scenario.
struct SafetyTestRig {
    handle: Option<SafetyThreadHandle>,
    shutdown: ShutdownSignal,
}

impl SafetyTestRig {
    fn spawn() -> Self {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());
        Self {
            handle: Some(handle),
            shutdown,
        }
    }

    fn inputs(&self) -> &Arc<SafetyInputs> {
        self.handle
            .as_ref()
            .expect("safety handle is present until Drop runs")
            .inputs()
    }

    fn handle(&self) -> &SafetyThreadHandle {
        self.handle
            .as_ref()
            .expect("safety handle is present until Drop runs")
    }
}

impl Drop for SafetyTestRig {
    fn drop(&mut self) {
        self.shutdown.trigger();
        if let Some(handle) = self.handle.take() {
            // Swallow join errors during teardown so a scenario-level
            // panic surfaces the original failure rather than a join
            // diagnostic. Tests that want to observe join errors can
            // shut down explicitly before dropping.
            let _ = handle.join();
        }
    }
}

/// Poll `pred` at [`POLL_INTERVAL`] until it returns `true` or
/// [`CONVERGE_TIMEOUT`] elapses. Panics with `msg` on timeout so the
/// test surfaces the exact convergence that failed.
fn wait_until(mut pred: impl FnMut() -> bool, msg: &str) {
    let deadline = Instant::now() + CONVERGE_TIMEOUT;
    while Instant::now() < deadline {
        if pred() {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
    assert!(
        pred(),
        "wait_until timed out after {CONVERGE_TIMEOUT:?}: {msg}"
    );
}

/// Build a `Discharging` [`BatteryStatus`] at the given `SoC`. Other
/// fields inherit [`BatteryStatus::UNKNOWN`] (25 °C, no flags) so
/// thermal / protection axes stay in their nominal bands and don't
/// contaminate SoC-driven assertions.
fn discharging_at_soc(soc: f32) -> BatteryStatus {
    BatteryStatus {
        preferred_soc: soc,
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    }
}

/// Build a `Charging` [`BatteryStatus`] with an explicit timestamp.
/// `pack_current_a = -5.0` (negative = charging per the `BatteryStatus`
/// sign convention) keeps the no-current-flow detector quiet so this
/// scenario targets the SoC-stagnation path specifically.
fn charging_at(timestamp_ms: u64, soc: f32) -> BatteryStatus {
    BatteryStatus {
        timestamp_ms,
        preferred_soc: soc,
        pack_current_a: -5.0,
        charge_state: ChargeState::Charging,
        ..BatteryStatus::UNKNOWN
    }
}

// ── Scenario 1: Battery drain ─────────────────────────────────────────

/// As the pack's `SoC` drops through the Warning (≤15 %) and Danger
/// (≤8 %) bands, *both* the safety grade and the motion envelope
/// tighten on the same tick, and the fleet-facing
/// [`ChargeDemand`](probe_robot::ChargeDemand) ladder mirrors the
/// safety-grade transitions. This is the core integration guarantee of
/// TASK-103: a single `SoC` reading drives three independent monitors
/// (safety alarm, power envelope, charge demand) to coherent outputs.
#[test]
fn scenario_battery_drain_contracts_speed_and_envelope() {
    let rig = SafetyTestRig::spawn();

    // ── Baseline: healthy discharge at 50 % SoC.
    //
    // `SafetyInputs::new` seeds the battery at SoC = 1.0 (healthy row of
    // the derate table), which also produces the same "no alarm,
    // velocity factor 1.0, no charge demand" surface as the 50 % frame.
    // The pre-first-tick published envelope is
    // [`MotionEnvelope::UNRESTRICTED`](probe_robot::MotionEnvelope::UNRESTRICTED)
    // though — `max_linear_accel = INFINITY` — so the wait condition
    // explicitly pins the cap to the nominal (finite) value to prove
    // the `PowerEnvelope` has actually run at least once.
    rig.inputs().set_battery_status(discharging_at_soc(0.50));
    wait_until(
        || {
            let env = rig.handle().motion_envelope();
            rig.handle().safety_grade().is_none()
                && (env.max_linear_accel - probe_robot::DEFAULT_MAX_LINEAR_ACCEL).abs() < 1e-6
                && (env.velocity_factor - 1.0).abs() < 1e-6
                && rig.handle().health_demand().charge == ChargeDemand::None
        },
        "baseline: grade=None, envelope pinned to nominal, charge demand=None",
    );
    let env_healthy = rig.handle().motion_envelope();

    // ── Mid-drain: Warning band (0.10–0.20 row of the derate table
    // gives velocity_factor = 0.8; SoC ≤ 0.15 gives Warning grade and
    // Warning demand).
    rig.inputs().set_battery_status(discharging_at_soc(0.12));
    wait_until(
        || rig.handle().safety_grade() == Some(AlarmGrade::Warning),
        "mid-drain: grade=Warning at SoC 0.12",
    );
    let env_mid = rig.handle().motion_envelope();
    let demand_mid = rig.handle().health_demand();
    assert!(
        (env_mid.velocity_factor - 0.8).abs() < 1e-6,
        "mid-drain velocity_factor should be 0.8, got {}",
        env_mid.velocity_factor,
    );
    assert!(
        env_mid.max_linear_accel < env_healthy.max_linear_accel,
        "mid-drain must tighten the linear accel cap ({} ≥ {})",
        env_mid.max_linear_accel,
        env_healthy.max_linear_accel,
    );
    assert_eq!(
        demand_mid.charge,
        ChargeDemand::Warning,
        "mid-drain fleet demand must climb to Warning alongside the grade",
    );
    assert_eq!(
        demand_mid.thermal,
        ThermalDemand::None,
        "mid-drain must not spill onto the thermal axis",
    );
    assert_eq!(
        demand_mid.service,
        ServiceDemand::None,
        "mid-drain must not spill onto the service axis",
    );

    // ── Deep drain: Danger band (SoC < 0.10 gives factor 0.5; SoC ≤
    // 0.08 gives Danger grade and Danger demand).
    rig.inputs().set_battery_status(discharging_at_soc(0.05));
    wait_until(
        || rig.handle().safety_grade() == Some(AlarmGrade::Danger),
        "deep drain: grade=Danger at SoC 0.05",
    );
    let env_deep = rig.handle().motion_envelope();
    let demand_deep = rig.handle().health_demand();
    assert!(
        (env_deep.velocity_factor - 0.5).abs() < 1e-6,
        "deep drain velocity_factor should be 0.5, got {}",
        env_deep.velocity_factor,
    );
    assert!(
        env_deep.max_linear_accel < env_mid.max_linear_accel,
        "deep drain must tighten further than mid-drain ({} ≥ {})",
        env_deep.max_linear_accel,
        env_mid.max_linear_accel,
    );
    assert_eq!(
        demand_deep.charge,
        ChargeDemand::Danger,
        "deep drain fleet demand must be Danger",
    );
    assert_eq!(
        demand_deep.thermal,
        ThermalDemand::None,
        "deep drain must not spill onto the thermal axis",
    );
}

// ── Scenario 2: Charge stagnation ─────────────────────────────────────

/// Five minutes of `Charging` at flat `SoC` trips the
/// [`ChargeProgressMonitor`](probe_robot::ChargeProgressMonitor)
/// stagnation fault, which escalates the worst-wins alarm to `Warning`
/// and surfaces
/// [`ServiceDemand::ChargerNotProgressing`](probe_robot::ServiceDemand::ChargerNotProgressing).
/// The battery itself is healthy (50 % `SoC`, room temperature), so no
/// other `HealthDemand` axis should raise.
///
/// Time is driven by advancing the published
/// [`BatteryStatus::timestamp_ms`] field — the monitor reads that as
/// its "now" source, so the 5 minute window is exercised in two
/// safety-loop ticks rather than requiring a real 5 minute sleep.
#[test]
fn scenario_charge_stagnation_raises_charger_demand() {
    let rig = SafetyTestRig::spawn();

    // ── Seed the progress tracker by publishing a Charging frame at
    // ts = 0. The tracker transitions `Inactive → Tracking` on this
    // frame; we need the safety loop to actually observe it before we
    // advance the clock, or the monitor would see a single ts = 300_000
    // frame and seed `Tracking` from that instant (never accumulating
    // elapsed time). There is no externally visible signal that marks
    // the seed — the demand and grade stay at `None` / `None` either
    // way — so a small fixed settlement window is unavoidable here.
    rig.inputs().set_battery_status(charging_at(0, 0.50));
    thread::sleep(TRACKER_SEED_SETTLEMENT);

    // ── Advance past the 5 min stagnation window with flat `SoC` and
    // flat (meaningful-magnitude) current. The stagnation path is the
    // only progress fault that can fire here; the no-current path is
    // refreshed every tick by the non-zero pack current.
    rig.inputs().set_battery_status(charging_at(300_000, 0.50));

    wait_until(
        || rig.handle().health_demand().service == ServiceDemand::ChargerNotProgressing,
        "stagnation: ServiceDemand::ChargerNotProgressing must surface after the window",
    );
    assert_eq!(
        rig.handle().safety_grade(),
        Some(AlarmGrade::Warning),
        "stagnation fault must raise Warning via the worst-wins combiner",
    );
    let demand = rig.handle().health_demand();
    assert_eq!(
        demand.charge,
        ChargeDemand::None,
        "50 % SoC must NOT raise charge demand — stagnation is a service concern",
    );
    assert_eq!(
        demand.thermal,
        ThermalDemand::None,
        "25 °C must NOT raise thermal demand",
    );
}

// ── Scenario 3: Charge contactor conducting ───────────────────────────

/// With the charge contactor closed — the vehicle is electrically
/// coupled to a charger — motion is interlocked regardless of battery
/// state. This routes through the
/// [`check_interlocks`](probe_robot::check_interlocks)
/// `ChargeContactorConducting` rule and forces `Emergency`.
///
/// The battery is fully healthy here, which locks the interlock
/// invariant: motion gating for a closed charge contactor rides on the
/// [`AlarmGrade`](probe_robot::AlarmGrade) path alone. Neither the
/// envelope (`PowerEnvelope` does not read contactor state) nor the
/// `HealthDemand` axes (`HealthDemand::from_signals` does not read
/// contactor state either) should see any effect. The B-side of the
/// `Emergency → velocity = 0` pipe is already covered by the Step 8
/// smoke test `envelope_flows_into_control_loop` and the
/// `envelope_does_not_delay_emergency_stop` regression guard in
/// [`probe_robot::runtime`](probe_robot::runtime).
#[test]
fn scenario_charge_contactor_closed_forces_emergency() {
    let rig = SafetyTestRig::spawn();

    rig.inputs().set_contactor_status(ContactorBankStatus {
        charge_state: Some(ContactorState::Closed),
        ..ContactorBankStatus::UNKNOWN
    });

    wait_until(
        || rig.handle().safety_grade() == Some(AlarmGrade::Emergency),
        "charge contactor Closed must force Emergency via the interlock rule",
    );
    let demand = rig.handle().health_demand();
    assert_eq!(
        demand,
        HealthDemand::NONE,
        "interlock is an AlarmGrade concern only — every demand axis must stay clean",
    );
    let env = rig.handle().motion_envelope();
    assert!(
        (env.velocity_factor - 1.0).abs() < 1e-6,
        "PowerEnvelope does not read contactor state — factor must stay nominal, got {}",
        env.velocity_factor,
    );
}

// ── Scenario 4: Thermal runaway ───────────────────────────────────────

/// The `THERMAL_RUNAWAY` protection flag elevates the safety grade all
/// the way to `Critical` (per the essence Q2 mapping) and routes onto
/// [`ThermalDemand::Evacuate`](probe_robot::ThermalDemand::Evacuate)
/// without populating
/// [`ServiceDemand::ProtectionTripped`](probe_robot::ServiceDemand::ProtectionTripped).
///
/// This is the routing-separation invariant called out in
/// [`ServiceDemand::from_signals`](probe_robot::ServiceDemand::from_signals):
/// thermal runaway is a thermal concern, not a service concern, and
/// the two demand axes must stay orthogonal so fleet-side consumers
/// can handle each independently. Temperature is pinned at 25 °C to
/// prove the flag — not temperature — is what drives `Evacuate`.
#[test]
fn scenario_thermal_runaway_raises_critical_and_evacuate() {
    let rig = SafetyTestRig::spawn();

    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        max_cell_temp_c: 25.0,
        protection_flags: BmsProtectionFlags::THERMAL_RUNAWAY,
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    });

    wait_until(
        || rig.handle().safety_grade() == Some(AlarmGrade::Critical),
        "thermal runaway must elevate the grade to Critical",
    );
    let demand = rig.handle().health_demand();
    assert_eq!(
        demand.thermal,
        ThermalDemand::Evacuate,
        "thermal runaway must route to ThermalDemand::Evacuate",
    );
    assert_ne!(
        demand.service,
        ServiceDemand::ChargerNotProgressing,
        "thermal runaway must not be classified as a charger-progress concern",
    );
    assert_ne!(
        demand.service,
        ServiceDemand::ProtectionTripped,
        "thermal runaway must stay OFF the service axis — it belongs on the thermal \
         axis per ServiceDemand::from_signals routing rules",
    );
    assert_eq!(
        demand.charge,
        ChargeDemand::None,
        "80 % SoC must NOT raise charge demand",
    );
}

// ── Scenario 5: Low-quality BMS thermal ladder (RSK-009 regression) ──

/// A low-quality BMS IC fails to raise any thermal protection flag as
/// cell temperature climbs. Under the pre-Amendment #3 pipeline this
/// was the RSK-009 weakest-link scenario: safety grade stayed
/// `None` / `Healthy` even while the pack baked toward thermal
/// runaway, because the grade-path depended entirely on BMS flags.
///
/// ADR-005 Amendment #3 (TASK-125) added a continuous-value thermal
/// path in [`SafetyMonitor::classify_thermal`] that reads
/// `max_cell_temp_c` directly and bumps the grade independently of
/// `protection_flags`. This scenario drives a temperature ladder with
/// `protection_flags = empty()` the entire way and asserts that the
/// grade still walks through `Warning` → `Danger` → `Emergency` at the
/// configured thresholds.
///
/// The scenario also cross-checks that the thermal axis stays
/// independent of:
///
/// - `ThermalDemand` (fleet-routing axis, different thresholds per
///   TASK-103 Q5 — `Monitor` 45 / `Isolate` 50 / `Evacuate`
///   `THERMAL_RUNAWAY`). `ThermalDemand::Evacuate` must NOT appear here
///   because no runaway flag is ever set — only the continuous value
///   climbs. Amendment #3 explicitly keeps `ThermalDemand` thresholds
///   on a separate UI axis from the safety grade thresholds.
/// - `ServiceDemand`. Thermal concern must not contaminate the service
///   axis (mirrors the guardrail scenario 4 already enforces for the
///   flag-driven Critical path).
#[test]
fn scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag() {
    let rig = SafetyTestRig::spawn();

    // Helper: publish a battery snapshot with an explicit temperature
    // and no BMS protection flags, then wait for BOTH axes to
    // converge. Dual-axis convergence is required because successive
    // steps in the ladder may share the same grade (e.g. steps 1 & 2
    // both expect `None`) or the same thermal demand (e.g. steps 3 &
    // 4 both expect `Isolate`) — a single-axis predicate could return
    // immediately before the safety loop processes the new snapshot.
    let climb = |temp_c: f32,
                 expected_grade: Option<AlarmGrade>,
                 expected_thermal: ThermalDemand,
                 note: &str| {
        rig.inputs().set_battery_status(BatteryStatus {
            preferred_soc: 0.80,
            max_cell_temp_c: temp_c,
            protection_flags: BmsProtectionFlags::empty(),
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        });
        wait_until(
            || {
                rig.handle().safety_grade() == expected_grade
                    && rig.handle().health_demand().thermal == expected_thermal
            },
            &format!(
                "{note}: (grade, thermal) must converge to \
                     ({expected_grade:?}, {expected_thermal:?}) at {temp_c} °C",
            ),
        );
    };

    // Step 1: baseline 25 °C — well below the Warning entry (50 °C).
    // Safety grade and demand must stay clean.
    climb(25.0, None, ThermalDemand::None, "baseline healthy");
    let demand = rig.handle().health_demand();
    assert_ne!(
        demand.service,
        ServiceDemand::ChargerNotProgressing,
        "thermal ladder must not touch the service axis",
    );
    assert_ne!(
        demand.service,
        ServiceDemand::ProtectionTripped,
        "thermal ladder without a flag must not route to ProtectionTripped",
    );

    // Step 2: 47 °C — within the `ThermalDemand::Monitor` band (> 45)
    // but still below the safety Warning entry (50). Amendment #3's
    // axis independence is visible here: the fleet-routing axis lights
    // up while the safety grade stays clean.
    climb(
        47.0,
        None,
        ThermalDemand::Monitor,
        "monitor band below warning entry",
    );

    // Step 3: 52 °C — crosses the safety Warning entry (50) AND the
    // fleet Isolate threshold (50). Both axes tighten together but via
    // independent classifiers — a point asserted by the dual-axis
    // convergence in `climb`.
    climb(
        52.0,
        Some(AlarmGrade::Warning),
        ThermalDemand::Isolate,
        "warning entry",
    );

    // Step 4: 57 °C — crosses the safety Danger entry (55). The fleet
    // axis already at `Isolate` stays there.
    climb(
        57.0,
        Some(AlarmGrade::Danger),
        ThermalDemand::Isolate,
        "danger entry",
    );

    // Step 5: 62 °C — crosses the safety Emergency entry (60). This
    // is the core RSK-009 regression assertion: Emergency is reached
    // **without any BMS flag**, purely from the continuous temperature
    // reading. Pre-Amendment #3 this would have stayed at None.
    climb(
        62.0,
        Some(AlarmGrade::Emergency),
        ThermalDemand::Isolate,
        "emergency entry (RSK-009)",
    );
    let demand = rig.handle().health_demand();
    assert_ne!(
        demand.thermal,
        ThermalDemand::Evacuate,
        "Evacuate is reserved for THERMAL_RUNAWAY flag — must stay unreachable \
         on a flag-free ladder even at 62 °C",
    );
    assert_ne!(
        demand.service,
        ServiceDemand::ProtectionTripped,
        "thermal concern at 62 °C without flags must not contaminate the service axis",
    );
}
