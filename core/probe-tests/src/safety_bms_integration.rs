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
//! The nine scenarios cover the essence decisions from session #032
//! (TASK-103 Q1~Q9) plus the Amendment #3 extensions (TASK-125 RSK-009)
//! and the TASK-103R (RV-103-06) recovery / multi-axis / release
//! extensions:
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
//! 5. **Low-quality BMS thermal ladder** (TASK-125 Phase D, RSK-009) —
//!    a flag-free continuous-temperature ladder drives the grade
//!    through `Warning → Danger → Emergency` proving Amendment #3's
//!    independent thermal path is wired end-to-end.
//! 6. **`SoC` recovery hysteresis** (TASK-103R S-6, RV-103-06) — on
//!    the upward recovery from Danger, the Warning (15 ↔ 18 %) and
//!    Caution (20 ↔ 23 %) bands latch so transient `SoC` rebounds do
//!    not prematurely clear the alarm.
//! 7. **Critical releases to Emergency on flag clear** (TASK-103R S-7)
//!    — `THERMAL_RUNAWAY` clear releases Critical, but the Amendment #3
//!    continuous thermal path holds Emergency until the pack cools
//!    through the Danger→Warning hysteresis (53 °C exit).
//! 8. **Multi-axis mix: calibration + stagnation** (TASK-103R S-8) —
//!    `CALIBRATION_INVALID` (AlarmGrade=Warning) and a 5-minute
//!    charge-stagnation (ServiceDemand=ChargerNotProgressing) surface
//!    *concurrently* on independent axes — neither masks the other.
//! 9. **`BatteryStateBlocksMotion` release** (TASK-103R S-9) — the
//!    `ChargeState::PreCharging` interlock forces Emergency and
//!    clears on transition back to `Idle`; the release is a regression
//!    guard against a stale-latch bug.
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
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone(), None);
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

/// Wait until the safety grade matches `expected_grade` AND the
/// published [`HealthDemand`] satisfies `demand_pred`. Ladder scenarios
/// need dual-axis convergence because a single-axis predicate can
/// return on a stale tick when consecutive steps share one of the two
/// values (e.g. `ThermalDemand::Isolate` persists across both the
/// Warning and Danger thermal steps, so waiting on the grade alone or
/// the thermal axis alone would race). The caller supplies the demand
/// side as a closure so each scenario can target the axis it actually
/// exercises — charge (S-6), thermal (S-5 / S-7), or service (S-8).
fn converge_to(
    rig: &SafetyTestRig,
    expected_grade: Option<AlarmGrade>,
    demand_pred: impl Fn(&HealthDemand) -> bool,
    note: &str,
) {
    wait_until(
        || {
            rig.handle().safety_grade() == expected_grade
                && demand_pred(&rig.handle().health_demand())
        },
        note,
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

    // Helper: publish a flag-free battery snapshot at `temp_c` and
    // await dual-axis convergence on (grade, thermal) via the module-
    // level `converge_to` helper. Dual-axis is required because
    // consecutive ladder steps share one axis (e.g. `Isolate` persists
    // across steps 3-5 while the grade still climbs) — a single-axis
    // wait could return on a stale tick.
    let step = |temp_c: f32,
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
        converge_to(
            &rig,
            expected_grade,
            |d| d.thermal == expected_thermal,
            &format!(
                "{note}: (grade, thermal) must converge to \
                     ({expected_grade:?}, {expected_thermal:?}) at {temp_c} °C",
            ),
        );
    };

    // Step 1: baseline 25 °C — well below the Warning entry (50 °C).
    // Safety grade and demand must stay clean.
    step(25.0, None, ThermalDemand::None, "baseline healthy");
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
    step(
        47.0,
        None,
        ThermalDemand::Monitor,
        "monitor band below warning entry",
    );

    // Step 3: 52 °C — crosses the safety Warning entry (50) AND the
    // fleet Isolate threshold (50). Both axes tighten together but via
    // independent classifiers — a point asserted by the dual-axis
    // convergence in `converge_to`.
    step(
        52.0,
        Some(AlarmGrade::Warning),
        ThermalDemand::Isolate,
        "warning entry",
    );

    // Step 4: 57 °C — crosses the safety Danger entry (55). The fleet
    // axis already at `Isolate` stays there.
    step(
        57.0,
        Some(AlarmGrade::Danger),
        ThermalDemand::Isolate,
        "danger entry",
    );

    // Step 5: 62 °C — crosses the safety Emergency entry (60). This
    // is the core RSK-009 regression assertion: Emergency is reached
    // **without any BMS flag**, purely from the continuous temperature
    // reading. Pre-Amendment #3 this would have stayed at None.
    step(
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

// ── Scenario 6: SoC recovery hysteresis (TASK-103R S-6, RV-103-06) ───

/// As `SoC` recovers upward from the Warning band, the Warning (15 ↔
/// 18 %) and Caution (20 ↔ 23 %) hysteresis windows latch the grade so
/// a transient rebound cannot prematurely clear the alarm. The ladder
/// here interleaves "just inside the hysteresis window" steps (Warning
/// latched at 17 %, Caution latched at 22 %) with "past the window"
/// exit steps (Caution at 19 %, Healthy at 24 %) to prove both the
/// latch-on-entry and release-on-exit edges.
///
/// Hysteresis applies **only** on the upward recovery out of Warning /
/// Caution (per [`SafetyMonitor::classify_soc`] — Q6 from the TASK-103
/// essence). Danger → Warning is immediate by design; this scenario
/// therefore starts from an initial Warning entry rather than a Danger
/// entry so the whole ladder covers the hysteresis windows that
/// actually latch.
#[test]
fn scenario_soc_recovery_hysteresis_upward() {
    let rig = SafetyTestRig::spawn();

    // Seed at 10 % SoC — within the Warning band (8 % < SoC ≤ 15 %)
    // so the monitor latches `SocBand::Warning` on the first tick that
    // the safety loop observes. This is the starting point from which
    // the recovery ladder climbs.
    rig.inputs().set_battery_status(discharging_at_soc(0.10));
    converge_to(
        &rig,
        Some(AlarmGrade::Warning),
        |d| d.charge == ChargeDemand::Warning,
        "baseline: grade=Warning at SoC 0.10",
    );

    // Step 1: 17 % — pure classification would exit to Caution (17 ≤
    // 20 = caution threshold), but the hysteresis window is [15, 18)
    // so the monitor must STAY at Warning. This is the core
    // "transient rebound does not clear the alarm" assertion.
    rig.inputs().set_battery_status(discharging_at_soc(0.17));
    converge_to(
        &rig,
        Some(AlarmGrade::Warning),
        |d| d.charge == ChargeDemand::Warning,
        "hysteresis latch: 0.17 stays Warning (pure=Caution, gated by 15 + 0.03 = 0.18)",
    );

    // Step 2: 19 % — past the Warning hysteresis exit (≥ 0.18) so
    // the band releases to Caution. ChargeDemand tracks.
    rig.inputs().set_battery_status(discharging_at_soc(0.19));
    converge_to(
        &rig,
        Some(AlarmGrade::Caution),
        |d| d.charge == ChargeDemand::Caution,
        "hysteresis release: 0.19 exits Warning to Caution",
    );

    // Step 3: 22 % — pure classification would exit to Healthy (22 >
    // 20 = caution threshold), but the Caution hysteresis window is
    // [20, 23) so the band must STAY at Caution.
    rig.inputs().set_battery_status(discharging_at_soc(0.22));
    converge_to(
        &rig,
        Some(AlarmGrade::Caution),
        |d| d.charge == ChargeDemand::Caution,
        "hysteresis latch: 0.22 stays Caution (pure=Healthy, gated by 20 + 0.03 = 0.23)",
    );

    // Step 4: 24 % — past the Caution hysteresis exit (≥ 0.23) so
    // the band releases to Healthy. ChargeDemand clears.
    rig.inputs().set_battery_status(discharging_at_soc(0.24));
    converge_to(
        &rig,
        None,
        |d| d.charge == ChargeDemand::None,
        "hysteresis release: 0.24 exits Caution to Healthy",
    );

    // Cross-axis sanity: the recovery must not have contaminated
    // thermal or service axes (the pack is room-temp with no flags).
    let demand = rig.handle().health_demand();
    assert_eq!(
        demand.thermal,
        ThermalDemand::None,
        "SoC recovery must not spill onto the thermal axis",
    );
    assert_eq!(
        demand.service,
        ServiceDemand::None,
        "SoC recovery must not spill onto the service axis",
    );
}

// ── Scenario 7: Critical releases to Emergency on flag clear (S-7) ──

/// `THERMAL_RUNAWAY` assert pins the grade at `Critical` (TASK-103 Q2
/// flag mapping). When the flag clears but the pack is still over the
/// 60 °C Emergency threshold, the grade must release *downward* to
/// `Emergency` — not to `None` — because the Amendment #3 continuous
/// thermal path holds the alarm independently of the BMS flag.
///
/// This is the regression guard for the pre-Amendment #3 weakness
/// where thermal severity depended entirely on BMS flags: a flag clear
/// at 65 °C would have dropped the grade to `None` even though the
/// pack was still baking. Post-Amendment #3, the continuous path keeps
/// the alarm alive until the pack actually cools.
///
/// The scenario walks the grade all the way down: Critical → Emergency
/// → Danger (57 °C) → Danger latched by hysteresis (54 °C stays
/// Danger because `temp > 55 − 2 = 53`) → Warning (52 °C exits the
/// Danger hysteresis window). The hysteresis latch step is the
/// regression guard for the Danger → Warning transition documented in
/// [`SafetyMonitor::classify_thermal`].
#[test]
fn scenario_critical_releases_to_emergency_on_flag_clear() {
    let rig = SafetyTestRig::spawn();

    // Step 0: 65 °C + THERMAL_RUNAWAY flag — flag maps to Critical
    // and the continuous path maps to Emergency; worst-wins surfaces
    // Critical because Critical > Emergency in `AlarmGrade`.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        max_cell_temp_c: 65.0,
        protection_flags: BmsProtectionFlags::THERMAL_RUNAWAY,
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        Some(AlarmGrade::Critical),
        |d| d.thermal == ThermalDemand::Evacuate,
        "Critical entry: THERMAL_RUNAWAY + 65 °C → Critical + Evacuate",
    );

    // Step 1: 65 °C, flag CLEARED — Critical releases, but the
    // continuous thermal path still reads 65 °C which is ≥ 60 so the
    // grade drops only to Emergency. This is the RV-103-06 S-7 core
    // assertion: Amendment #3's continuous path prevents a flag-only
    // drop to `None`.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        max_cell_temp_c: 65.0,
        protection_flags: BmsProtectionFlags::empty(),
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        Some(AlarmGrade::Emergency),
        |d| d.thermal == ThermalDemand::Isolate,
        "flag clear at 65 °C releases Critical to Emergency (continuous path holds)",
    );

    // Step 2: 57 °C — crosses back below Emergency (60) but still
    // within Danger (≥ 55). Fleet-routing stays at `Isolate`.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        max_cell_temp_c: 57.0,
        protection_flags: BmsProtectionFlags::empty(),
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        Some(AlarmGrade::Danger),
        |d| d.thermal == ThermalDemand::Isolate,
        "cool to 57 °C: Emergency → Danger",
    );

    // Step 3: 54 °C — pure classification would exit to Warning (54
    // < 55) but the Danger → Warning hysteresis window is
    // (55 − 2, 55] = (53, 55]. 54 is inside so the band STAYS at
    // Danger. This is the thermal equivalent of the SoC hysteresis
    // latch in S-6.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        max_cell_temp_c: 54.0,
        protection_flags: BmsProtectionFlags::empty(),
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        Some(AlarmGrade::Danger),
        |d| d.thermal == ThermalDemand::Isolate,
        "hysteresis latch: 54 °C stays Danger (pure=Warning, gated by 55 − 2 = 53)",
    );

    // Step 4: 52 °C — past the Danger hysteresis exit (≤ 53) so
    // the band releases to Warning. Fleet axis stays `Isolate`
    // because its threshold is ≥ 50 — a TASK-125 Q3 axis-independence
    // property: safety grade thresholds and ThermalDemand thresholds
    // live on different knobs.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        max_cell_temp_c: 52.0,
        protection_flags: BmsProtectionFlags::empty(),
        charge_state: ChargeState::Discharging,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        Some(AlarmGrade::Warning),
        |d| d.thermal == ThermalDemand::Isolate,
        "hysteresis release: 52 °C exits Danger to Warning",
    );
}

// ── Scenario 8: Multi-axis mix — calibration + stagnation (S-8) ──────

/// `CALIBRATION_INVALID` flag routes to `AlarmGrade::Warning` (TASK-103
/// Q2 flag mapping) AND to `ServiceDemand::CalibrationInvalid`. A
/// concurrent 5-minute charge stagnation raises the progress fault,
/// which ALSO escalates the grade to Warning via the worst-wins
/// combiner AND surfaces `ServiceDemand::ChargerNotProgressing`.
///
/// Per the current `ServiceDemand` priority ordering
/// (`ChargerNotProgressing > CalibrationInvalid` — see
/// `ServiceDemand::from_signals` in `probe_robot::health`), the service
/// axis resolves to `ChargerNotProgressing`. The calibration concern
/// still surfaces on the grade axis as Warning.
///
/// The assertion target is **axis independence**: the grade axis and
/// the service axis each carry one of the two concerns concurrently,
/// and neither masks the other. This mirrors the axis-independence
/// pattern from scenario 5 but across grade/service instead of
/// grade/thermal.
#[test]
fn scenario_multi_axis_mix_calibration_and_charger_not_progressing() {
    let rig = SafetyTestRig::spawn();

    // Seed the progress tracker at ts = 0 with CALIBRATION_INVALID
    // set and charging current flowing. Same settlement pattern as
    // scenario 2.
    rig.inputs().set_battery_status(BatteryStatus {
        timestamp_ms: 0,
        preferred_soc: 0.50,
        pack_current_a: -5.0,
        protection_flags: BmsProtectionFlags::CALIBRATION_INVALID,
        charge_state: ChargeState::Charging,
        ..BatteryStatus::UNKNOWN
    });
    thread::sleep(TRACKER_SEED_SETTLEMENT);

    // Advance past the 5 min stagnation window while keeping the
    // calibration flag asserted. Both signals now drive the safety
    // loop concurrently.
    rig.inputs().set_battery_status(BatteryStatus {
        timestamp_ms: 300_000,
        preferred_soc: 0.50,
        pack_current_a: -5.0,
        protection_flags: BmsProtectionFlags::CALIBRATION_INVALID,
        charge_state: ChargeState::Charging,
        ..BatteryStatus::UNKNOWN
    });

    converge_to(
        &rig,
        Some(AlarmGrade::Warning),
        |d| d.service == ServiceDemand::ChargerNotProgressing,
        "multi-axis mix: grade=Warning (calibration + stagnation worst-wins) + \
         service=ChargerNotProgressing (priority > CalibrationInvalid)",
    );

    // Axis-independence guardrails: the charge and thermal axes must
    // stay clean (50 % SoC, 25 °C default, no runaway flag).
    let demand = rig.handle().health_demand();
    assert_eq!(
        demand.charge,
        ChargeDemand::None,
        "50 % SoC must not raise charge demand on the mix scenario",
    );
    assert_eq!(
        demand.thermal,
        ThermalDemand::None,
        "calibration + stagnation must not spill onto the thermal axis",
    );
}

// ── Scenario 9: BatteryStateBlocksMotion release (TASK-103R S-9) ─────

/// The `BatteryStateBlocksMotion` interlock
/// (`ChargeState::PreCharging | Balancing | Fault`) forces the grade
/// to `Emergency` regardless of battery health. This scenario drives
/// the state `PreCharging → Idle` and asserts that the interlock
/// releases on the transition — a regression guard against any future
/// stale-latch bug in the interlock path.
///
/// Motion factor is not asserted here (that belongs to
/// `envelope_flows_into_control_loop` in `probe_robot::runtime` — see
/// scenario 3's note on the interlock B-side). This test focuses on
/// the grade-axis release only.
#[test]
fn scenario_battery_state_blocks_motion_release_timing() {
    let rig = SafetyTestRig::spawn();

    // Step 0: PreCharging — interlock fires, grade=Emergency.
    // Battery is otherwise healthy (80 % SoC, 25 °C) so the ONLY
    // source of Emergency is the interlock rule.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        charge_state: ChargeState::PreCharging,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        Some(AlarmGrade::Emergency),
        |_| true,
        "PreCharging: BatteryStateBlocksMotion forces Emergency",
    );

    // Step 1: Idle — interlock releases; no other alarm source is
    // active, so the grade must clear to None. This is the release
    // regression: prior to TASK-103 the interlock path shared state
    // with the SoC band and a sticky re-evaluation could have kept
    // Emergency asserted.
    rig.inputs().set_battery_status(BatteryStatus {
        preferred_soc: 0.80,
        charge_state: ChargeState::Idle,
        ..BatteryStatus::UNKNOWN
    });
    converge_to(
        &rig,
        None,
        |d| d == &HealthDemand::NONE,
        "Idle: interlock released, grade and all demand axes clear",
    );
}
