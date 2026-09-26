//! Shared threading primitives — heartbeat, shutdown, timing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    /// tick rate (~5.8 billion years at 10 ms ticks).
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

// ── Runtime health (lock-free, one consistent value) ───────────────────

/// The safety thread's whole output for one cycle, as a single value.
///
/// # Why one struct
///
/// The control loop reads the grade to decide on an emergency stop and the
/// envelope to shape the tick. With one cell per signal, published by
/// separate stores, a reader could pick up a grade from cycle *n* and an
/// envelope from cycle *n+1*. The mix is rare and benign in simulation, so no
/// test would show it, but "rare" is not a property a safety path should rely
/// on.
///
/// Bundling the three into one value and swapping it as a whole makes the mix
/// **structurally impossible**: there is one cell, and it always holds one
/// cycle's coherent output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuntimeHealthSnapshot {
    /// Worst-wins alarm grade for the cycle. `None` = no alarm.
    pub grade: Option<probe_robot::AlarmGrade>,
    /// Dynamic acceleration / velocity cap derived from the power envelope.
    /// Consumed by [`VelocityShaper`](probe_robot::motion::VelocityShaper)
    /// every control tick.
    pub envelope: MotionEnvelope,
    /// Orthogonal charge / thermal / service requests, published to the fleet
    /// at a slower cadence than the control tick.
    pub demand: HealthDemand,
    /// How many E-Stop clears the safety inputs had counted when this cycle
    /// sampled them. A reader that has just cleared the E-Stop ignores a
    /// full stop from a cycle that sampled before the clear.
    pub estop_clears: u64,
}

impl RuntimeHealthSnapshot {
    /// The startup value: no alarm, no motion cap, nothing demanded. The
    /// safety thread replaces it on its first cycle.
    pub const PERMISSIVE: Self = Self {
        grade: None,
        envelope: MotionEnvelope::UNRESTRICTED,
        demand: HealthDemand::NONE,
        estop_clears: 0,
    };

    /// Whether this cycle's grade demands a full stop
    /// ([`Emergency`](probe_robot::AlarmGrade::Emergency) or
    /// [`Critical`](probe_robot::AlarmGrade::Critical)).
    #[must_use]
    pub fn is_full_stop(&self) -> bool {
        self.grade
            .is_some_and(probe_robot::AlarmGrade::is_full_stop)
    }
}

impl Default for RuntimeHealthSnapshot {
    fn default() -> Self {
        Self::PERMISSIVE
    }
}

/// Reader slots a safety health channel keeps beside its shared peek slot:
/// the control loop takes one, and the rest leave room for other long-lived
/// readers.
const HEALTH_READERS: usize = 4;

/// A channel for the safety thread's cycle output: one [`HealthPublisher`]
/// (the safety thread) and a [`SharedHealth`] view any number of readers can
/// clone. Allocates once, here.
#[must_use]
pub fn health_channel() -> (HealthPublisher, SharedHealth) {
    let writer = crate::exchange::broadcast(RuntimeHealthSnapshot::PERMISSIVE, HEALTH_READERS);
    let view = SharedHealth {
        handle: writer.handle(),
    };
    (
        HealthPublisher {
            writer,
            last: RuntimeHealthSnapshot::PERMISSIVE,
        },
        view,
    )
}

/// The writing end of a [`health_channel`], owned by the safety thread.
///
/// Readers never wait on it and it never waits on them, and a reader always
/// gets one whole cycle's output: grade, envelope and demand from the same
/// cycle.
pub struct HealthPublisher {
    writer: crate::exchange::BroadcastWriter<RuntimeHealthSnapshot>,
    last: RuntimeHealthSnapshot,
}

impl HealthPublisher {
    /// Publish a whole cycle's output. Wait-free.
    pub fn publish(&mut self, snapshot: RuntimeHealthSnapshot) {
        self.last = snapshot;
        self.writer.publish(snapshot);
    }

    /// The last published cycle.
    #[must_use]
    pub fn last(&self) -> RuntimeHealthSnapshot {
        self.last
    }

    /// Fail-safe publish for the panic / shutdown paths: latch the grade at
    /// `Emergency` (or leave it if something worse is already latched) and cap
    /// motion at [`MotionEnvelope::FULL_STOP`], carrying everything else of
    /// the last cycle forward.
    pub fn publish_emergency_full_stop(&mut self) {
        let current = self.last;
        let grade = match current.grade {
            Some(existing) => Some(existing.max(probe_robot::AlarmGrade::Emergency)),
            None => Some(probe_robot::AlarmGrade::Emergency),
        };
        self.publish(RuntimeHealthSnapshot {
            grade,
            envelope: MotionEnvelope::FULL_STOP,
            ..current
        });
    }
}

/// A view of a [`health_channel`] that any thread can clone.
///
/// A real-time reader takes its own slot with [`subscribe`](Self::subscribe)
/// once and reads through it every cycle; other readers use
/// [`snapshot`](Self::snapshot).
#[derive(Clone)]
pub struct SharedHealth {
    handle: crate::exchange::BroadcastHandle<RuntimeHealthSnapshot>,
}

impl SharedHealth {
    /// A reader of its own, or `None` when every reader slot is taken.
    #[must_use]
    pub fn subscribe(&self) -> Option<HealthReader> {
        self.handle
            .subscribe()
            .map(|reader| HealthReader { reader })
    }

    /// Read the current snapshot once. For non-real-time readers: see
    /// [`BroadcastHandle::peek`](crate::exchange::BroadcastHandle::peek).
    #[must_use]
    pub fn snapshot(&self) -> RuntimeHealthSnapshot {
        self.handle.peek()
    }

    /// Current alarm grade. Readers that need two or more fields must call
    /// [`Self::snapshot`] once rather than two of these.
    #[must_use]
    pub fn grade(&self) -> Option<probe_robot::AlarmGrade> {
        self.snapshot().grade
    }

    /// Current motion envelope. See the note on [`Self::grade`].
    #[must_use]
    pub fn envelope(&self) -> MotionEnvelope {
        self.snapshot().envelope
    }

    /// Current health demand. See the note on [`Self::grade`].
    #[must_use]
    pub fn demand(&self) -> HealthDemand {
        self.snapshot().demand
    }
}

/// A real-time reader of a [`health_channel`], holding its own slot.
pub struct HealthReader {
    reader: crate::exchange::Subscriber<RuntimeHealthSnapshot>,
}

impl HealthReader {
    /// The newest published cycle. Wait-free.
    pub fn snapshot(&mut self) -> RuntimeHealthSnapshot {
        self.reader.read()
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
    /// without a clock. Measuring the sleep only measures the OS scheduler: on
    /// a shared CI runner that reading is noise, and a 50 ms tick after 10 ms
    /// of work lands above 45 ms whether or not anything was compensated, so
    /// such an assertion cannot fail either way.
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
    fn health_defaults_are_permissive() {
        let (_publisher, health) = health_channel();
        let snap = health.snapshot();
        assert_eq!(snap.grade, None);
        assert_eq!(snap.envelope, MotionEnvelope::UNRESTRICTED);
        assert_eq!(snap.demand, HealthDemand::NONE);
        assert!(!snap.is_full_stop());
    }

    #[test]
    fn health_publishes_a_whole_cycle() {
        let (mut publisher, health) = health_channel();
        let env = MotionEnvelope::new(1.2, 0.8, 0.6);
        let demand = HealthDemand {
            charge: probe_robot::ChargeDemand::Warning,
            thermal: probe_robot::ThermalDemand::Monitor,
            service: probe_robot::ServiceDemand::ChargerNotProgressing,
        };
        publisher.publish(RuntimeHealthSnapshot {
            grade: Some(probe_robot::AlarmGrade::Warning),
            envelope: env,
            demand,
            estop_clears: 0,
        });

        let snap = health.snapshot();
        assert_eq!(snap.grade, Some(probe_robot::AlarmGrade::Warning));
        assert_eq!(snap.envelope, env);
        assert_eq!(snap.demand, demand);
        assert_eq!(health.grade(), Some(probe_robot::AlarmGrade::Warning));
        assert_eq!(health.envelope(), env);
        assert_eq!(health.demand(), demand);
    }

    #[test]
    fn full_stop_follows_the_grade_not_the_envelope() {
        let (mut publisher, health) = health_channel();
        for (grade, expected) in [
            (None, false),
            (Some(probe_robot::AlarmGrade::Caution), false),
            (Some(probe_robot::AlarmGrade::Danger), false),
            (Some(probe_robot::AlarmGrade::Emergency), true),
            (Some(probe_robot::AlarmGrade::Critical), true),
        ] {
            publisher.publish(RuntimeHealthSnapshot {
                grade,
                ..RuntimeHealthSnapshot::PERMISSIVE
            });
            assert_eq!(
                health.snapshot().is_full_stop(),
                expected,
                "grade {grade:?}"
            );
        }
    }

    /// The panic / shutdown path must not be able to *lower* the grade: a
    /// `Critical` fault outranks the `Emergency` it latches, and the demand
    /// axis rides along untouched.
    #[test]
    fn emergency_full_stop_latches_upward_and_keeps_demand() {
        let demand = HealthDemand {
            charge: probe_robot::ChargeDemand::Warning,
            ..HealthDemand::NONE
        };
        let (mut publisher, health) = health_channel();
        publisher.publish(RuntimeHealthSnapshot {
            grade: Some(probe_robot::AlarmGrade::Critical),
            envelope: MotionEnvelope::UNRESTRICTED,
            demand,
            estop_clears: 0,
        });

        publisher.publish_emergency_full_stop();

        let snap = health.snapshot();
        assert_eq!(
            snap.grade,
            Some(probe_robot::AlarmGrade::Critical),
            "Critical outranks the latched Emergency"
        );
        assert_eq!(snap.envelope, MotionEnvelope::FULL_STOP);
        assert_eq!(snap.demand, demand, "the advisory axis rides along");

        // From no alarm at all, it latches Emergency.
        let (mut publisher, health) = health_channel();
        publisher.publish_emergency_full_stop();
        assert_eq!(
            health.snapshot().grade,
            Some(probe_robot::AlarmGrade::Emergency)
        );
    }

    /// A writer alternates between two internally coherent cycles; a reader
    /// must never observe a field from one paired with a field from the other.
    ///
    /// With one cell per field this fails: the reader catches the window
    /// between the grade store and the envelope store. With one swapped
    /// snapshot it cannot, because there is nothing to interleave.
    #[test]
    fn a_reader_never_observes_two_cycles_mixed() {
        use std::sync::atomic::{AtomicBool, Ordering};

        // Two cycles whose fields are *all* distinct, so any mix is visible.
        let calm = RuntimeHealthSnapshot {
            grade: None,
            envelope: MotionEnvelope::UNRESTRICTED,
            demand: HealthDemand::NONE,
            estop_clears: 0,
        };
        let alarmed = RuntimeHealthSnapshot {
            grade: Some(probe_robot::AlarmGrade::Emergency),
            envelope: MotionEnvelope::FULL_STOP,
            demand: HealthDemand {
                charge: probe_robot::ChargeDemand::Danger,
                ..HealthDemand::NONE
            },
            estop_clears: 1,
        };

        let (mut publisher, health) = health_channel();
        let mut reader = health.subscribe().expect("reader slot");
        let stop = Arc::new(AtomicBool::new(false));

        let writer = {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut alarm = false;
                while !stop.load(Ordering::Relaxed) {
                    publisher.publish(if alarm { alarmed } else { calm });
                    alarm = !alarm;
                }
            })
        };

        // 200k reads is enough to hit the publish window many times over on any
        // runner; separate stores per field lose this within a few thousand.
        let mut seen_calm = 0_u32;
        let mut seen_alarmed = 0_u32;
        for _ in 0..200_000 {
            let snap = reader.snapshot();
            assert!(
                snap == calm || snap == alarmed,
                "observed a mix of two cycles: {snap:?}"
            );
            if snap == calm {
                seen_calm += 1;
            } else {
                seen_alarmed += 1;
            }
        }

        stop.store(true, Ordering::Relaxed);
        writer.join().expect("writer thread panicked");

        // Guard the guard: if the reader only ever saw one cycle the assertion
        // above proved nothing about the publish window.
        assert!(
            seen_calm > 0 && seen_alarmed > 0,
            "the reader never raced the writer (calm={seen_calm}, alarmed={seen_alarmed}) \
             — this test would pass on a broken implementation too"
        );
    }

    #[test]
    fn health_clone_shares_storage() {
        let (mut publisher, h1) = health_channel();
        let h2 = h1.clone();
        publisher.publish_emergency_full_stop();
        assert_eq!(h1.grade(), Some(probe_robot::AlarmGrade::Emergency));
        assert_eq!(h2.envelope(), MotionEnvelope::FULL_STOP);
        assert_eq!(h2.grade(), Some(probe_robot::AlarmGrade::Emergency));
    }

    #[test]
    fn tick_timer_interval() {
        let timer = TickTimer::from_ms(20);
        assert_eq!(timer.interval_ms(), 20);
        assert_eq!(timer.interval(), std::time::Duration::from_millis(20));
    }

    /// Compensation is arithmetic, so assert the arithmetic. Sleeping and
    /// measuring fails on loaded CI runners and cannot fail where it matters:
    /// 50 ms of interval after 10 ms of work clears a `>= 45 ms` floor whether
    /// the timer subtracted the work or slept the whole interval.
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

    /// Work that outlasts the tick has nothing left to wait for (`None`);
    /// finishing exactly on time still leaves a zero remainder.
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
