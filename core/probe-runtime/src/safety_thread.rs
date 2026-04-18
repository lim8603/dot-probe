//! SafetyThread — independent safety monitoring at 10 ms (RT-high).
//!
//! Runs on a dedicated OS thread, separate from the control loop.
//! Publishes safety state via [`SharedSafetyState`] (lock-free atomic).

use std::thread::{self, JoinHandle};

use probe_robot::safety::SafetyMonitor;
use probe_robot::snapshot::{BatteryStatus, ContactorBankStatus};

use crate::thread::{Heartbeat, SharedSafetyState, ShutdownSignal, TickTimer};

/// Configuration for the safety thread.
#[derive(Debug, Clone)]
pub struct SafetyThreadConfig {
    /// Tick interval in milliseconds. Default: 10.
    pub interval_ms: u64,
    /// Battery caution threshold. Default: 0.20.
    pub battery_caution: f64,
    /// Battery warning threshold. Default: 0.15.
    pub battery_warning: f64,
    /// Battery danger threshold. Default: 0.08.
    pub battery_danger: f64,
    /// Battery emergency threshold. Default: 0.03.
    pub battery_emergency: f64,
}

impl Default for SafetyThreadConfig {
    fn default() -> Self {
        // Match SafetyMonitor::new() defaults exactly.
        Self {
            interval_ms: 10,
            battery_caution: 0.20,
            battery_warning: 0.15,
            battery_danger: 0.08,
            battery_emergency: 0.03,
        }
    }
}

/// Shared state that the safety thread reads each cycle.
///
/// Updated by the ControlThread or AsyncBridge with the latest
/// sensor/battery readings.
pub struct SafetyInputs {
    battery: std::sync::atomic::AtomicU64,
    estop_requested: std::sync::atomic::AtomicBool,
}

impl SafetyInputs {
    #[must_use]
    pub fn new(initial_battery: f64) -> Self {
        Self {
            battery: std::sync::atomic::AtomicU64::new(initial_battery.to_bits()),
            estop_requested: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn set_battery(&self, level: f64) {
        // Clamp to [0, 1] — out-of-range values are still stored but
        // SafetyMonitor::check() treats NaN/Inf as Emergency.
        let clamped = if level.is_nan() || level.is_infinite() {
            level // let SafetyMonitor handle fail-safe
        } else {
            level.clamp(0.0, 1.0)
        };
        self.battery
            .store(clamped.to_bits(), std::sync::atomic::Ordering::Release);
    }

    #[must_use]
    pub fn battery(&self) -> f64 {
        f64::from_bits(self.battery.load(std::sync::atomic::Ordering::Acquire))
    }

    pub fn request_estop(&self) {
        self.estop_requested
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn clear_estop(&self) {
        self.estop_requested
            .store(false, std::sync::atomic::Ordering::Release);
    }

    #[must_use]
    pub fn is_estop_requested(&self) -> bool {
        self.estop_requested
            .load(std::sync::atomic::Ordering::Acquire)
    }
}

impl std::fmt::Debug for SafetyInputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SafetyInputs")
            .field("battery", &self.battery())
            .field("estop", &self.is_estop_requested())
            .finish()
    }
}

/// Handle to a running safety thread.
///
/// Safety-critical state is accessed via methods to prevent accidental
/// direct mutation (e.g. resetting safety_state to NORMAL).
pub struct SafetyThreadHandle {
    join: Option<JoinHandle<()>>,
    pub(crate) heartbeat: Heartbeat,
    pub(crate) safety_state: SharedSafetyState,
    pub(crate) inputs: std::sync::Arc<SafetyInputs>,
}

impl SafetyThreadHandle {
    /// Get the heartbeat for supervisor monitoring.
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Read the current safety grade.
    pub fn safety_grade(&self) -> Option<probe_robot::AlarmGrade> {
        self.safety_state.to_alarm_grade()
    }

    /// Request E-Stop activation.
    pub fn request_estop(&self) {
        self.inputs.request_estop();
    }

    /// Get shared inputs (for battery updates from control thread).
    pub fn inputs(&self) -> &std::sync::Arc<SafetyInputs> {
        &self.inputs
    }
}

impl SafetyThreadHandle {
    /// Join the thread (blocks until it exits).
    pub fn join(mut self) -> Result<(), crate::error::RuntimeError> {
        if let Some(handle) = self.join.take() {
            handle
                .join()
                .map_err(|e| crate::error::RuntimeError::ThreadPanic {
                    name: "SafetyThread".into(),
                    message: format!("{e:?}"),
                })
        } else {
            Ok(())
        }
    }
}

/// Spawn the safety thread.
///
/// Returns a handle with the heartbeat, shared safety state, and input
/// channels for updating battery/estop from other threads.
pub fn spawn(config: SafetyThreadConfig, shutdown: ShutdownSignal) -> SafetyThreadHandle {
    let heartbeat = Heartbeat::new();
    let safety_state = SharedSafetyState::new();
    let inputs = std::sync::Arc::new(SafetyInputs::new(1.0));

    let hb = heartbeat.clone();
    let ss = safety_state.clone();
    let inp = inputs.clone();

    let ss_panic = ss.clone();
    let shutdown_panic = shutdown.clone();
    let join = thread::Builder::new()
        .name("probe-safety".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                safety_loop(config, shutdown.clone(), hb, ss.clone(), inp);
            }));
            if result.is_err() {
                // Fail-safe: set EMERGENCY and trigger shutdown on panic.
                ss_panic.set_grade(Some(probe_robot::AlarmGrade::Emergency));
                shutdown_panic.trigger();
                tracing::error!("SafetyThread panicked — set EMERGENCY and triggered shutdown");
            }
        })
        .expect("failed to spawn safety thread");

    SafetyThreadHandle {
        join: Some(join),
        heartbeat,
        safety_state,
        inputs,
    }
}

fn safety_loop(
    config: SafetyThreadConfig,
    shutdown: ShutdownSignal,
    heartbeat: Heartbeat,
    safety_state: SharedSafetyState,
    inputs: std::sync::Arc<SafetyInputs>,
) {
    let timer = TickTimer::from_ms(config.interval_ms);
    let mut monitor = SafetyMonitor::new();
    if let Err(e) = monitor.set_battery_thresholds(
        config.battery_caution,
        config.battery_warning,
        config.battery_danger,
        config.battery_emergency,
    ) {
        tracing::error!(
            "SafetyThread: invalid battery thresholds — {e}. Using defaults as fail-safe."
        );
    }

    tracing::info!("SafetyThread started (interval={}ms)", config.interval_ms);

    while !shutdown.is_triggered() {
        let started = timer.begin();

        // E-Stop is passed to `SafetyMonitor::check` as a parameter
        // rather than latched inside the monitor: `SafetyInputs` is
        // already the authoritative software E-Stop state (held until
        // `clear_estop()`), so mirroring the flag would only create a
        // second source of truth that can drift. The parameter path
        // produces the same worst-wins Emergency without any sync.
        let battery = inputs.battery();
        let estop = inputs.is_estop_requested();
        let battery_status = battery_status_from_scalar(battery);
        let alarm = monitor.check(&battery_status, &ContactorBankStatus::UNKNOWN, estop);

        // Log alarm state transitions for audit trail.
        let new_grade = SharedSafetyState::from_alarm_grade(alarm);
        let old_grade = safety_state.get();
        if new_grade != old_grade {
            tracing::warn!(
                "SafetyThread: alarm transition {} → {} (battery={:.3}, estop={})",
                old_grade,
                new_grade,
                battery,
                estop,
            );
        }

        // Publish to shared atomic state (type-safe).
        safety_state.set_grade(alarm);

        heartbeat.beat();
        timer.wait(started);
    }

    tracing::info!("SafetyThread shutting down");
}

/// Build a minimal [`BatteryStatus`] from a scalar SoC reading.
///
/// The `SafetyInputs` struct currently carries only the battery level,
/// so the safety thread can't populate protection flags or charge
/// state from live BMS telemetry. The synthesised status leaves those
/// fields at their permissive defaults and feeds the SoC as
/// `preferred_soc`; NaN / Inf propagate unchanged so the monitor can
/// apply the sensor-fail-safe path.
///
/// TASK-103 Step 7 will replace this helper with a real snapshot once
/// `SafetyInputs` is widened to carry a full [`BatteryStatus`] /
/// [`ContactorBankStatus`] atomic pair.
fn battery_status_from_scalar(soc: f64) -> BatteryStatus {
    // Cast is safe: SoC is a normalized level in `[0, 1]` plus the
    // NaN / Inf fail-safe inputs, all of which survive an `f32` round
    // trip without changing the alarm classification.
    #[allow(clippy::cast_possible_truncation)]
    let preferred_soc = soc as f32;
    BatteryStatus {
        preferred_soc,
        ..BatteryStatus::UNKNOWN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safety_inputs_battery() {
        let inp = SafetyInputs::new(1.0);
        assert!((inp.battery() - 1.0).abs() < 1e-9);
        inp.set_battery(0.5);
        assert!((inp.battery() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn safety_inputs_estop() {
        let inp = SafetyInputs::new(1.0);
        assert!(!inp.is_estop_requested());
        inp.request_estop();
        assert!(inp.is_estop_requested());
        inp.clear_estop();
        assert!(!inp.is_estop_requested());
    }

    #[test]
    fn spawn_and_shutdown() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());

        // Let it run a few cycles
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Should have heartbeats
        assert!(handle.heartbeat.count() > 0);

        // Normal state
        assert_eq!(handle.safety_state.get(), SharedSafetyState::NORMAL);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn detects_low_battery() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());

        // Set battery to emergency level
        handle.inputs.set_battery(0.03);

        // Wait for safety thread to detect
        std::thread::sleep(std::time::Duration::from_millis(50));

        assert_eq!(handle.safety_state.get(), SharedSafetyState::EMERGENCY);

        shutdown.trigger();
        handle.join().unwrap();
    }

    #[test]
    fn detects_estop() {
        let shutdown = ShutdownSignal::new();
        let handle = spawn(SafetyThreadConfig::default(), shutdown.clone());

        handle.inputs.request_estop();
        std::thread::sleep(std::time::Duration::from_millis(50));

        assert_eq!(handle.safety_state.get(), SharedSafetyState::EMERGENCY);

        handle.inputs.clear_estop();
        std::thread::sleep(std::time::Duration::from_millis(50));

        assert_eq!(handle.safety_state.get(), SharedSafetyState::NORMAL);

        shutdown.trigger();
        handle.join().unwrap();
    }
}
