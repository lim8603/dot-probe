//! Shared threading primitives — heartbeat, shutdown, timing.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use probe_robot::{HealthDemand, MotionEnvelope};

// ── Shutdown Signal ────────────────────────────────────────────────────

/// Cooperative shutdown flag shared across all threads.
///
/// One-shot: once triggered, it cannot be reset. Create a new instance
/// for each process lifecycle.
#[derive(Debug, Clone)]
pub struct ShutdownSignal {
    flag: Arc<AtomicBool>,
}

impl ShutdownSignal {
    #[must_use]
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Signal all threads to shut down.
    pub fn trigger(&self) {
        self.flag.store(true, Ordering::Release);
    }

    /// Check if shutdown has been requested.
    #[must_use]
    pub fn is_triggered(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

impl Default for ShutdownSignal {
    fn default() -> Self {
        Self::new()
    }
}

// ── Heartbeat ──────────────────────────────────────────────────────────

/// Atomic heartbeat counter — each thread increments on every cycle.
///
/// The supervisor checks that the counter advances within the expected
/// interval. If it stalls, the thread is presumed hung or panicked.
#[derive(Debug, Clone)]
pub struct Heartbeat {
    counter: Arc<AtomicU64>,
}

impl Heartbeat {
    #[must_use]
    pub fn new() -> Self {
        Self {
            counter: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Called by the owning thread at the end of each cycle.
    ///
    /// Wraps on u64 overflow — practically unreachable at any realistic
    /// tick rate (~58 billion years at 10ms ticks).
    pub fn beat(&self) {
        self.counter.fetch_add(1, Ordering::Release);
    }

    /// Read the current counter value (called by supervisor).
    #[must_use]
    pub fn count(&self) -> u64 {
        self.counter.load(Ordering::Acquire)
    }
}

impl Default for Heartbeat {
    fn default() -> Self {
        Self::new()
    }
}

// ── Safety State (lock-free) ───────────────────────────────────────────

/// Atomic safety state shared between `SafetyThread` and `ControlThread`.
///
/// Encoding: 0 = Normal, 1 = Caution, 2 = Warning, 3 = Danger,
/// 4 = Emergency, 5 = Critical.
/// `ControlThread` reads this without locking — always gets the latest
/// safety assessment from `SafetyThread`.
#[derive(Debug, Clone)]
pub struct SharedSafetyState {
    state: Arc<AtomicU8>,
}

impl SharedSafetyState {
    /// Safety grade encoding constants.
    pub const NORMAL: u8 = 0;
    pub const CAUTION: u8 = 1;
    pub const WARNING: u8 = 2;
    pub const DANGER: u8 = 3;
    pub const EMERGENCY: u8 = 4;
    pub const CRITICAL: u8 = 5;

    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(AtomicU8::new(Self::NORMAL)),
        }
    }

    /// Update the safety state (called by `SafetyThread`).
    ///
    /// Accepts `Option<AlarmGrade>` for type safety — callers cannot
    /// pass invalid u8 values that would be misinterpreted as NORMAL.
    pub fn set_grade(&self, grade: Option<probe_robot::AlarmGrade>) {
        self.state
            .store(Self::from_alarm_grade(grade), Ordering::Release);
    }

    /// Raw u8 setter — for internal/test use only.
    /// Clamps unknown values to CRITICAL as fail-safe.
    pub fn set(&self, grade: u8) {
        let safe = if grade > Self::CRITICAL {
            Self::CRITICAL
        } else {
            grade
        };
        self.state.store(safe, Ordering::Release);
    }

    /// Read the current safety state (called by `ControlThread`).
    #[must_use]
    pub fn get(&self) -> u8 {
        self.state.load(Ordering::Acquire)
    }

    /// Convert atomic value to `Option<AlarmGrade>`.
    ///
    /// Fail-safe: unknown values (should never occur after `set()` clamp)
    /// map to `Critical` rather than `None`, to avoid masking faults.
    #[must_use]
    pub fn to_alarm_grade(&self) -> Option<probe_robot::AlarmGrade> {
        match self.get() {
            Self::NORMAL => None,
            Self::CAUTION => Some(probe_robot::AlarmGrade::Caution),
            Self::WARNING => Some(probe_robot::AlarmGrade::Warning),
            Self::DANGER => Some(probe_robot::AlarmGrade::Danger),
            Self::EMERGENCY => Some(probe_robot::AlarmGrade::Emergency),
            Self::CRITICAL => Some(probe_robot::AlarmGrade::Critical),
            _ => {
                // Should never reach here after set() clamp.
                // Fail-safe: treat as Critical rather than Normal.
                Some(probe_robot::AlarmGrade::Critical)
            }
        }
    }

    /// Convert `Option<AlarmGrade>` to atomic value.
    #[must_use]
    pub fn from_alarm_grade(grade: Option<probe_robot::AlarmGrade>) -> u8 {
        match grade {
            Some(probe_robot::AlarmGrade::Critical) => Self::CRITICAL,
            Some(probe_robot::AlarmGrade::Emergency) => Self::EMERGENCY,
            Some(probe_robot::AlarmGrade::Danger) => Self::DANGER,
            Some(probe_robot::AlarmGrade::Warning) => Self::WARNING,
            Some(probe_robot::AlarmGrade::Caution) => Self::CAUTION,
            None => Self::NORMAL,
        }
    }
}

impl Default for SharedSafetyState {
    fn default() -> Self {
        Self::new()
    }
}

// ── Health State ────────────────────────────────────────────────────────

/// Shared health signals published alongside [`SharedSafetyState`].
///
/// While [`SharedSafetyState`] drives hot-path motion gating (full-stop
/// on Emergency / Critical), [`SharedHealthState`] carries the two
/// auxiliary outputs the control thread and fleet telemetry need:
///
/// - [`MotionEnvelope`] — dynamic acceleration / velocity cap derived
///   from the power envelope. Consumed by
///   [`VelocityShaper`](probe_robot::motion::VelocityShaper) every tick.
/// - [`HealthDemand`] — orthogonal charge / thermal / service
///   requests published periodically to the fleet.
///
/// Both fields are guarded by their own `Mutex` so publishers and
/// readers do not contend on the same critical section. Critical
/// sections hold each mutex only for the duration of a `Copy` struct
/// read / write — cheap compared to the safety-loop period.
#[derive(Debug, Clone)]
pub struct SharedHealthState {
    envelope: Arc<Mutex<MotionEnvelope>>,
    demand: Arc<Mutex<HealthDemand>>,
}

impl SharedHealthState {
    /// Construct with permissive defaults: [`MotionEnvelope::UNRESTRICTED`]
    /// and [`HealthDemand::NONE`]. Safety-thread publishes the real
    /// values once the first tick executes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            envelope: Arc::new(Mutex::new(MotionEnvelope::UNRESTRICTED)),
            demand: Arc::new(Mutex::new(HealthDemand::NONE)),
        }
    }

    /// Publish a new motion envelope. Called by the safety thread each
    /// cycle after running the power envelope monitor.
    ///
    /// # Panics
    /// Panics if the `envelope` mutex is poisoned — fail-fast for safety.
    pub fn set_envelope(&self, envelope: MotionEnvelope) {
        let mut guard = self
            .envelope
            .lock()
            .expect("SharedHealthState::envelope mutex poisoned");
        *guard = envelope;
    }

    /// Read the latest motion envelope. The returned value is a `Copy`
    /// snapshot so the mutex is released before the caller uses it.
    ///
    /// # Panics
    /// Panics if the `envelope` mutex is poisoned.
    #[must_use]
    pub fn envelope(&self) -> MotionEnvelope {
        *self
            .envelope
            .lock()
            .expect("SharedHealthState::envelope mutex poisoned")
    }

    /// Publish a new health demand record.
    ///
    /// # Panics
    /// Panics if the `demand` mutex is poisoned.
    pub fn set_demand(&self, demand: HealthDemand) {
        let mut guard = self
            .demand
            .lock()
            .expect("SharedHealthState::demand mutex poisoned");
        *guard = demand;
    }

    /// Read the latest health demand record.
    ///
    /// # Panics
    /// Panics if the `demand` mutex is poisoned.
    #[must_use]
    pub fn demand(&self) -> HealthDemand {
        *self
            .demand
            .lock()
            .expect("SharedHealthState::demand mutex poisoned")
    }
}

impl Default for SharedHealthState {
    fn default() -> Self {
        Self::new()
    }
}

// ── TickTimer ──────────────────────────────────────────────────────────

/// Fixed-interval tick timer that compensates for execution time.
///
/// ```text
/// loop {
///     let started = timer.begin();
///     // ... do work ...
///     timer.wait(started); // sleep for remaining interval
/// }
/// ```
pub struct TickTimer {
    interval: std::time::Duration,
}

impl TickTimer {
    /// Build a `TickTimer` with the given interval in milliseconds.
    ///
    /// # Panics
    /// Panics if `ms == 0` — a zero-interval timer is ambiguous and
    /// almost certainly a configuration bug.
    #[must_use]
    pub fn from_ms(ms: u64) -> Self {
        assert!(ms > 0, "TickTimer interval must be > 0, got {ms}");
        Self {
            interval: std::time::Duration::from_millis(ms),
        }
    }

    /// Begin a tick cycle. Returns the instant it started.
    #[must_use]
    pub fn begin(&self) -> Instant {
        Instant::now()
    }

    /// How much of the tick is left after `elapsed` of work, or `None` if the
    /// work overran it.
    ///
    /// Split out from [`Self::wait`] so the compensation rule can be asserted
    /// without a clock. Measuring the sleep instead only ever measured the OS
    /// scheduler: on a shared CI runner that reading is noise, and — worse — a
    /// 50 ms tick after 10 ms of work lands above 45 ms whether or not anything
    /// was compensated, so the assertion could not fail either way (#130).
    #[must_use]
    pub fn remaining(&self, elapsed: std::time::Duration) -> Option<std::time::Duration> {
        self.interval.checked_sub(elapsed)
    }

    /// Sleep for the remaining interval after work is done.
    /// Returns the actual elapsed time.
    ///
    /// On overrun, yields to avoid starving other threads on the same
    /// core (especially important when safety and control share a core).
    // TODO: Replace std::thread::sleep with probe-clock precision sleep
    // for sub-16ms intervals on Windows (timer resolution ~15.6ms).
    pub fn wait(&self, started: Instant) -> std::time::Duration {
        if let Some(remaining) = self.remaining(started.elapsed()) {
            std::thread::sleep(remaining);
        } else {
            tracing::warn!(
                "tick overrun: {:?} > {:?}",
                started.elapsed(),
                self.interval
            );
            std::thread::yield_now();
        }
        started.elapsed()
    }

    /// The configured interval.
    #[must_use]
    pub fn interval(&self) -> std::time::Duration {
        self.interval
    }

    /// The configured interval in milliseconds.
    ///
    /// Safe: `from_ms(u64)` is the only constructor, so the value always
    /// fits in u64.
    #[must_use]
    pub fn interval_ms(&self) -> u64 {
        #[allow(clippy::cast_possible_truncation)]
        let ms = self.interval.as_millis() as u64;
        ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shutdown_signal() {
        let sig = ShutdownSignal::new();
        assert!(!sig.is_triggered());
        sig.trigger();
        assert!(sig.is_triggered());
    }

    #[test]
    fn shutdown_signal_clone() {
        let sig1 = ShutdownSignal::new();
        let sig2 = sig1.clone();
        sig1.trigger();
        assert!(sig2.is_triggered());
    }

    #[test]
    fn heartbeat_increments() {
        let hb = Heartbeat::new();
        assert_eq!(hb.count(), 0);
        hb.beat();
        hb.beat();
        assert_eq!(hb.count(), 2);
    }

    #[test]
    fn heartbeat_clone_shares() {
        let hb1 = Heartbeat::new();
        let hb2 = hb1.clone();
        hb1.beat();
        assert_eq!(hb2.count(), 1);
    }

    #[test]
    fn safety_state_roundtrip() {
        let ss = SharedSafetyState::new();
        assert_eq!(ss.get(), SharedSafetyState::NORMAL);
        assert!(ss.to_alarm_grade().is_none());

        ss.set(SharedSafetyState::EMERGENCY);
        assert_eq!(ss.get(), SharedSafetyState::EMERGENCY);
        assert_eq!(
            ss.to_alarm_grade(),
            Some(probe_robot::AlarmGrade::Emergency),
        );
    }

    #[test]
    fn safety_state_from_alarm_grade() {
        assert_eq!(
            SharedSafetyState::from_alarm_grade(Some(probe_robot::AlarmGrade::Warning)),
            SharedSafetyState::WARNING,
        );
        assert_eq!(
            SharedSafetyState::from_alarm_grade(None),
            SharedSafetyState::NORMAL,
        );
    }

    #[test]
    fn health_state_defaults_are_permissive() {
        let hs = SharedHealthState::new();
        assert_eq!(hs.envelope(), MotionEnvelope::UNRESTRICTED);
        assert_eq!(hs.demand(), HealthDemand::NONE);
    }

    #[test]
    fn health_state_publishes_envelope_and_demand() {
        let hs = SharedHealthState::new();
        let env = MotionEnvelope::new(1.2, 0.8, 0.6);
        let demand = HealthDemand {
            charge: probe_robot::ChargeDemand::Warning,
            thermal: probe_robot::ThermalDemand::Monitor,
            service: probe_robot::ServiceDemand::ChargerNotProgressing,
        };
        hs.set_envelope(env);
        hs.set_demand(demand);
        assert_eq!(hs.envelope(), env);
        assert_eq!(hs.demand(), demand);
    }

    #[test]
    fn health_state_clone_shares_storage() {
        let hs1 = SharedHealthState::new();
        let hs2 = hs1.clone();
        hs1.set_envelope(MotionEnvelope::FULL_STOP);
        assert_eq!(hs2.envelope(), MotionEnvelope::FULL_STOP);
    }

    #[test]
    fn tick_timer_interval() {
        let timer = TickTimer::from_ms(20);
        assert_eq!(timer.interval_ms(), 20);
        assert_eq!(timer.interval(), std::time::Duration::from_millis(20));
    }

    /// Compensation is arithmetic, so assert the arithmetic. The old version of
    /// this test slept and measured, which made it fail on loaded macOS CI
    /// runners — and, less obviously, made it unable to fail at all where it
    /// mattered: 50 ms of interval after 10 ms of work clears a `>= 45 ms` floor
    /// whether the timer subtracted the work or slept the whole interval (#130).
    #[test]
    fn tick_timer_compensates_for_work_already_done() {
        let timer = TickTimer::from_ms(50);
        assert_eq!(
            timer.remaining(std::time::Duration::from_millis(10)),
            Some(std::time::Duration::from_millis(40)),
            "the 10ms already spent must come off the tick"
        );
        // No work done: the whole interval is left.
        assert_eq!(
            timer.remaining(std::time::Duration::ZERO),
            Some(std::time::Duration::from_millis(50))
        );
    }

    /// Work that outlasts the tick has nothing left to wait for, and the
    /// boundary belongs to the overrun side — sleeping zero is a syscall that
    /// buys nothing.
    #[test]
    fn tick_timer_reports_overrun_rather_than_a_zero_wait() {
        let timer = TickTimer::from_ms(50);
        assert_eq!(
            timer.remaining(std::time::Duration::from_millis(50)),
            Some(std::time::Duration::ZERO),
            "exactly on time still has a (zero) remainder"
        );
        assert_eq!(timer.remaining(std::time::Duration::from_millis(51)), None);
    }

    /// The wall-clock half, kept deliberately loose: it exists only to catch a
    /// `wait` that never returns, not to measure the scheduler. Anything tighter
    /// is a bet on how busy the runner is.
    #[test]
    fn tick_timer_wait_returns() {
        let timer = TickTimer::from_ms(50);
        let started = timer.begin();
        std::thread::sleep(std::time::Duration::from_millis(10));
        let total = timer.wait(started);
        assert!(total >= std::time::Duration::from_millis(10));
        assert!(total < std::time::Duration::from_secs(5));
    }
}
