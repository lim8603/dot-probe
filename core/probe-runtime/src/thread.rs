//! Shared threading primitives — heartbeat, shutdown, timing.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use probe_robot::{HealthDemand, MotionEnvelope};

use crate::tick_stats::TickStats;

// ── Shutdown Signal ────────────────────────────────────────────────────

/// Cooperative shutdown flag shared across all threads.
///
/// One-shot: once triggered, it cannot be reset. Create a new instance
/// for each process lifecycle.
#[derive(Debug, Clone)]
pub struct ShutdownSignal {
    flag: Arc<AtomicBool>,
    /// What went wrong, where the threads stop themselves.
    why: Arc<OnceLock<String>>,
}

impl ShutdownSignal {
    #[must_use]
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            why: Arc::default(),
        }
    }

    /// Signal all threads to shut down.
    pub fn trigger(&self) {
        self.flag.store(true, Ordering::Release);
    }

    /// Signals all threads to shut down as nobody asked for, because of `why`. The first
    /// reason stands, and one that comes once a shutdown is under way is none.
    pub fn trigger_for(&self, why: String) {
        if !self.is_triggered() {
            let _ = self.why.set(why);
        }
        self.trigger();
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

/// A read-only view of a process's [`ShutdownSignal`]: whether its threads still run,
/// without the power to stop them.
///
/// The threads stop on a shutdown asked for from outside, and also on their own: a
/// safety loop that panicked, or a thread the supervisor found stalled. A host that
/// waits only for its own stop request would keep a process whose robot no longer
/// runs, so it watches this as well.
#[derive(Debug, Clone)]
pub struct Liveness(ShutdownSignal);

impl Liveness {
    /// Polling period of [`stopped`](Self::stopped).
    const POLL: std::time::Duration = std::time::Duration::from_millis(50);

    #[must_use]
    pub fn new(signal: ShutdownSignal) -> Self {
        Self(signal)
    }

    /// Whether the threads still run.
    #[must_use]
    pub fn is_running(&self) -> bool {
        !self.0.is_triggered()
    }

    /// What went wrong, once the threads stopped on their own; `None` while they run, and
    /// for a shutdown asked for.
    #[must_use]
    pub fn why_stopped(&self) -> Option<&str> {
        self.0.why.get().map(String::as_str)
    }

    /// Resolves once the threads stop, whatever stopped them.
    pub async fn stopped(&self) {
        while self.is_running() {
            tokio::time::sleep(Self::POLL).await;
        }
    }
}

// ── Heartbeat ──────────────────────────────────────────────────────────

/// Atomic heartbeat counter — each thread increments on every cycle.
///
/// The supervisor checks that the counter advances within the expected
/// interval. If it stalls, the thread is presumed hung or panicked. A periodic
/// thread's timer also records how each cycle kept its deadline here
/// ([`TickTimer::recording`]), so whoever watches a thread can measure it too.
#[derive(Debug, Clone)]
pub struct Heartbeat {
    counter: Arc<AtomicU64>,
    ticks: Arc<TickStats>,
}

impl Heartbeat {
    #[must_use]
    pub fn new() -> Self {
        Self {
            counter: Arc::new(AtomicU64::new(0)),
            ticks: Arc::new(TickStats::new()),
        }
    }

    /// How the thread's cycles kept their deadlines.
    #[must_use]
    pub fn ticks(&self) -> &Arc<TickStats> {
        &self.ticks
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
    /// The cycle's raised alarms, after debounce (ADR-079 D3).
    pub alarms: probe_robot::ActiveAlarms,
    /// What stopped the robot fully since a person last reset it, still there or gone,
    /// but for the stop software asks for. A reader slower than the safety loop finds
    /// here a cause that came and went between two of its reads.
    pub stops: probe_robot::ActiveAlarms,
    /// The first alarm carrying [`grade`](Self::grade), reported alongside it.
    pub representative: Option<probe_robot::AlarmCode>,
    /// The field set the safety scanner confirmed, `None` without one or before its
    /// first report.
    pub field_set: Option<u8>,
    /// The scanner's breached warning fields, bit `i` for field `i + 1`.
    pub field_warnings: u16,
}

impl RuntimeHealthSnapshot {
    /// The startup value: no alarm, no motion cap, nothing demanded. The
    /// safety thread replaces it on its first cycle.
    pub const PERMISSIVE: Self = Self {
        grade: None,
        envelope: MotionEnvelope::UNRESTRICTED,
        demand: HealthDemand::NONE,
        estop_clears: 0,
        alarms: probe_robot::ActiveAlarms::NONE,
        stops: probe_robot::ActiveAlarms::NONE,
        representative: None,
        field_set: None,
        field_warnings: 0,
    };

    /// Whether this cycle demands a full stop: by its grade
    /// ([`Emergency`](probe_robot::AlarmGrade::Emergency) or
    /// [`Critical`](probe_robot::AlarmGrade::Critical)), or for a cause that is gone and
    /// nobody has reset.
    #[must_use]
    pub fn is_full_stop(&self) -> bool {
        !self.stops.is_empty()
            || self
                .grade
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

    /// Fail-safe publish for the panic path: raise `SAFETY_LOOP_STOPPED` at its
    /// catalog grade, the Critical fault only a restart clears, and cap motion at
    /// [`MotionEnvelope::FULL_STOP`], carrying everything else of the last cycle
    /// forward. A grade already as bad keeps its own representative alarm.
    pub fn publish_safety_loop_stopped(&mut self) {
        let current = self.last;
        let stopped = probe_robot::alarm::codes::SAFETY_LOOP_STOPPED;
        let (grade, representative) = match current.grade {
            Some(existing) if existing >= stopped.spec().grade => {
                (Some(existing), current.representative)
            }
            _ => (Some(stopped.spec().grade), Some(stopped)),
        };
        let mut alarms = current.alarms;
        alarms.raise(stopped);
        self.publish(RuntimeHealthSnapshot {
            grade,
            envelope: MotionEnvelope::FULL_STOP,
            alarms,
            representative,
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

/// Fixed-interval tick timer on absolute monotonic deadlines.
///
/// Each wait targets the previous deadline plus the interval, so the time a
/// tick takes, or a late wake-up, never shifts the ticks after it. A tick that
/// overruns so far that whole intervals were missed resumes at the next
/// deadline still ahead rather than running the missed ones back to back.
///
/// ```text
/// loop {
///     let started = timer.begin();
///     // ... do work ...
///     timer.wait(started); // sleep until the next deadline
/// }
/// ```
pub struct TickTimer {
    interval: std::time::Duration,
    next: Option<crate::realtime::MonoTime>,
    overruns: u64,
    /// The deadline the tick under way was due at; `None` on the first.
    due: Option<crate::realtime::MonoTime>,
    stats: Option<Arc<TickStats>>,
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
            next: None,
            overruns: 0,
            due: None,
            stats: None,
        }
    }

    /// Records how every tick keeps its deadline in `stats`.
    #[must_use]
    pub fn recording(mut self, stats: &Arc<TickStats>) -> Self {
        stats.set_interval(self.interval);
        self.stats = Some(Arc::clone(stats));
        self
    }

    /// Begin a tick cycle. Returns the instant it started.
    #[must_use]
    pub fn begin(&self) -> Instant {
        Instant::now()
    }

    /// Sleep until this tick's deadline; returns the time since `started`.
    ///
    /// The first deadline is one interval after `started`. An overrun is
    /// counted in [`overruns`](Self::overruns); only the first is logged, so
    /// an overloaded loop does not also format a log line every tick.
    pub fn wait(&mut self, started: Instant) -> std::time::Duration {
        let now = crate::realtime::MonoTime::now();
        let deadline = self
            .next
            .unwrap_or_else(|| now.saturating_sub(started.elapsed()) + self.interval);
        if let Some(stats) = &self.stats {
            stats.ticked(
                started.elapsed(),
                self.due.map(|due| now.saturating_since(due)),
                now >= deadline,
            );
        }
        if now < deadline {
            crate::realtime::sleep_until(deadline);
            if let Some(stats) = &self.stats {
                stats.woke(crate::realtime::MonoTime::now().saturating_since(deadline));
            }
        } else {
            self.overruns += 1;
            if self.overruns == 1 {
                tracing::warn!(
                    "tick overrun at {:?}; later overruns are counted, not logged",
                    self.interval
                );
            }
        }
        self.due = Some(deadline);
        self.next = Some(next_deadline(
            deadline,
            crate::realtime::MonoTime::now(),
            self.interval,
        ));
        started.elapsed()
    }

    /// Starts the ticks afresh from the next one, as after a pause: its deadline
    /// is one interval after it begins, and no overrun or response is counted
    /// for the time between.
    pub fn restart(&mut self) {
        self.next = None;
        self.due = None;
    }

    /// How many ticks overran their deadline.
    #[must_use]
    pub fn overruns(&self) -> u64 {
        self.overruns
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

/// The deadline after `deadline`: one interval on, or, when `now` is already
/// past that, the first deadline on the same grid that is still ahead.
fn next_deadline(
    deadline: crate::realtime::MonoTime,
    now: crate::realtime::MonoTime,
    interval: std::time::Duration,
) -> crate::realtime::MonoTime {
    let next = deadline + interval;
    if next > now {
        return next;
    }
    let behind = now.saturating_since(deadline).as_nanos();
    let skipped = behind / interval.as_nanos() + 1;
    let offset = u64::try_from(interval.as_nanos() * skipped).unwrap_or(u64::MAX);
    deadline + std::time::Duration::from_nanos(offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn liveness_resolves_once_the_threads_stop_whatever_stopped_them() {
        let signal = ShutdownSignal::new();
        let liveness = Liveness::new(signal.clone());
        assert!(liveness.is_running());
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(150), liveness.stopped())
                .await
                .is_err(),
            "running threads keep it waiting"
        );
        let watcher = tokio::spawn({
            let liveness = liveness.clone();
            async move { liveness.stopped().await }
        });
        signal.trigger();
        tokio::time::timeout(std::time::Duration::from_secs(2), watcher)
            .await
            .expect("resolves after the trigger")
            .unwrap();
        assert!(!liveness.is_running());
    }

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
            alarms: probe_robot::ActiveAlarms::NONE,
            stops: probe_robot::ActiveAlarms::NONE,
            representative: None,
            field_set: None,
            field_warnings: 0,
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

    /// The panic path must not be able to *lower* the grade or replace a worse
    /// alarm's representative, and the demand axis rides along untouched.
    #[test]
    fn a_stopped_safety_loop_latches_upward_and_keeps_demand() {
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
            alarms: probe_robot::ActiveAlarms::NONE,
            stops: probe_robot::ActiveAlarms::NONE,
            representative: None,
            field_set: None,
            field_warnings: 0,
        });

        publisher.publish_safety_loop_stopped();

        let snap = health.snapshot();
        assert_eq!(
            snap.grade,
            Some(probe_robot::AlarmGrade::Critical),
            "an existing Critical stays"
        );
        assert_eq!(snap.envelope, MotionEnvelope::FULL_STOP);
        assert_eq!(snap.demand, demand, "the advisory axis rides along");

        let stopped = probe_robot::alarm::codes::SAFETY_LOOP_STOPPED;
        assert!(snap.alarms.contains(stopped), "the stop is an alarm too");
        assert_eq!(snap.representative, None, "Critical keeps its own");

        // From no alarm at all, or a lower stop, it latches Critical: only a restart
        // clears a dead safety loop.
        let (mut publisher, health) = health_channel();
        publisher.publish_safety_loop_stopped();
        let snap = health.snapshot();
        assert_eq!(snap.grade, Some(probe_robot::AlarmGrade::Critical));
        assert_eq!(snap.representative, Some(stopped));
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
            alarms: probe_robot::ActiveAlarms::NONE,
            stops: probe_robot::ActiveAlarms::NONE,
            representative: None,
            field_set: None,
            field_warnings: 0,
        };
        let alarmed = RuntimeHealthSnapshot {
            grade: Some(probe_robot::AlarmGrade::Emergency),
            envelope: MotionEnvelope::FULL_STOP,
            demand: HealthDemand {
                charge: probe_robot::ChargeDemand::Danger,
                ..HealthDemand::NONE
            },
            estop_clears: 1,
            alarms: probe_robot::ActiveAlarms::NONE,
            stops: probe_robot::ActiveAlarms::NONE,
            representative: None,
            field_set: None,
            field_warnings: 0,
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

        // 200k reads is enough to hit the publish window many times over once the
        // writer runs; separate stores per field lose this within a few thousand.
        // A loaded runner may start the writer late, so reading goes on until
        // both cycles are seen, for up to ten seconds.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut seen_calm = 0_u32;
        let mut seen_alarmed = 0_u32;
        while seen_calm + seen_alarmed < 200_000
            || ((seen_calm == 0 || seen_alarmed == 0) && std::time::Instant::now() < deadline)
        {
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
        publisher.publish_safety_loop_stopped();
        assert_eq!(h1.grade(), Some(probe_robot::AlarmGrade::Critical));
        assert_eq!(h2.envelope(), MotionEnvelope::FULL_STOP);
        assert_eq!(h2.grade(), Some(probe_robot::AlarmGrade::Critical));
    }

    #[test]
    fn tick_timer_interval() {
        let timer = TickTimer::from_ms(20);
        assert_eq!(timer.interval_ms(), 20);
        assert_eq!(timer.interval(), std::time::Duration::from_millis(20));
    }

    #[test]
    fn a_recording_timer_records_every_tick_and_a_restart_counts_no_gap() {
        let stats = Arc::new(TickStats::new());
        let mut timer = TickTimer::from_ms(2).recording(&stats);
        for _ in 0..5 {
            let started = timer.begin();
            timer.wait(started);
        }
        let s = stats.summary();
        assert_eq!((s.interval_us, s.ticks), (2_000, 5));
        assert_eq!(s.response.samples, 4, "the first tick had no deadline");
        assert_eq!(s.wake.samples, 5 - s.overruns);

        // A pause far past the deadlines, as a device reconnects.
        std::thread::sleep(std::time::Duration::from_millis(20));
        timer.restart();
        let started = timer.begin();
        timer.wait(started);
        let after = stats.summary();
        assert_eq!(after.overruns, s.overruns, "no overrun for the pause");
        // Compared with the ticks before the pause, not with the pause's length: a
        // host that wakes the thread late has already put that lateness in them.
        assert_eq!(after.response, s.response, "no response across the pause");
    }

    /// Deadlines are arithmetic, so assert the arithmetic: measuring sleeps
    /// only measures the scheduler.
    #[test]
    fn the_next_deadline_stays_on_the_grid() {
        use crate::realtime::MonoTime;
        let ms = std::time::Duration::from_millis;
        let base = MonoTime::now();
        let interval = ms(10);

        // On time, or late by less than an interval: one interval on, however
        // long the tick took.
        assert_eq!(next_deadline(base, base, interval), base + ms(10));
        assert_eq!(next_deadline(base, base + ms(7), interval), base + ms(10));

        // Late by 25 ms: the deadlines at 10 and 20 are gone, the next is 30.
        assert_eq!(next_deadline(base, base + ms(25), interval), base + ms(30));
        // Exactly on a missed boundary still moves strictly ahead.
        assert_eq!(next_deadline(base, base + ms(20), interval), base + ms(30));
    }

    /// Drill, not a gate: 100 ticks of 10 ms with 3 ms of work each must
    /// end one second after the first began, give or take the last wake-up;
    /// relative sleeps would add every tick's oversleep to the total.
    #[test]
    #[ignore = "timing drill; run on a quiet machine or the real-time target"]
    fn ticks_do_not_drift() {
        let mut timer = TickTimer::from_ms(10);
        let first = Instant::now();
        for _ in 0..100 {
            let started = timer.begin();
            std::thread::sleep(std::time::Duration::from_millis(3));
            timer.wait(started);
        }
        let total = first.elapsed();
        eprintln!(
            "100 ticks of 10 ms took {total:?}, overruns {}",
            timer.overruns()
        );
        assert!(
            total < std::time::Duration::from_millis(1_005),
            "drifted: {total:?}"
        );
    }

    /// The wall-clock half, kept deliberately loose: it exists only to catch a
    /// `wait` that never returns, not to measure the scheduler. Anything tighter
    /// is a bet on how busy the runner is.
    #[test]
    fn tick_timer_wait_returns() {
        let mut timer = TickTimer::from_ms(50);
        let started = timer.begin();
        std::thread::sleep(std::time::Duration::from_millis(10));
        let total = timer.wait(started);
        assert!(total >= std::time::Duration::from_millis(10));
        assert!(total < std::time::Duration::from_secs(5));
    }
}
