//! Supervisor — heartbeat monitoring and health reporting.
//!
//! Runs as a tokio task. Periodically checks that each RT thread's
//! heartbeat counter is advancing. If a thread stalls, logs a warning
//! and triggers shutdown.
//!
//! The supervisor may itself be held up, with the whole process on a host that
//! stalls or alone on a busy runtime. The checks it missed are not made up for: made
//! at once they would find no heartbeat between them and take a thread that runs for
//! a stalled one. It checks once as it wakes and goes on from there, and logs how
//! late it woke, which tells a host that stalled from a thread that did.
//!
//! The time it slept through still counts against a thread that did not beat, as far as
//! another thread's beats show that the threads could run in it: a check for each whole
//! period of beats the other made. The clock alone cannot say so, as a host that stood
//! still passes for a thread that did. How many beats fill a period is learned from the
//! checks made on time that found the thread beating, and counts once they cover as long
//! as a stall takes to be declared: learned from less, the first few beats of a thread,
//! which may start long after the others, would pass for a period, and a robot whose
//! threads run would be stopped.

use std::time::Duration;

use tokio::time::Instant;

use crate::thread::{Heartbeat, ShutdownSignal};

/// How long a late wake logged keeps the next ones out of the log.
const LATE_LOG_REST: Duration = Duration::from_mins(1);

/// How long a thread may take from its start to its first cycle. A busy host lets a new
/// thread run late, and until each has run the robot is still starting up and moves
/// nothing: taken for stalled, it would go down each time it is started on such a host.
const STARTS_WITHIN: Duration = Duration::from_secs(10);

/// Supervisor configuration.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// How often to check heartbeats (ms). Default: 200.
    pub check_interval_ms: u64,
    /// How many consecutive stalls of a thread that ran before declaring failure.
    /// Default: 5.
    pub max_stall_count: u32,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            check_interval_ms: 200,
            max_stall_count: 5,
        }
    }
}

/// A thread being monitored.
#[derive(Debug)]
struct MonitoredThread {
    name: String,
    heartbeat: Heartbeat,
    last_count: u64,
    stall_count: u32,
    /// The most beats seen between two checks made on time; `0` before any.
    beats_a_check: u64,
    /// How many checks made on time that was learned from.
    learned_from: u32,
    /// When a check last found it had beaten; the start before any did.
    beaten: Instant,
}

impl MonitoredThread {
    /// How many checks' worth of its beats the thread made since the last check, now
    /// that it has beaten `current` times; `0` until that was learned from `enough` checks.
    fn checks_beaten(&self, current: u64, enough: u32) -> u64 {
        if self.learned_from < enough {
            return 0;
        }
        self.beats_since(current)
            .checked_div(self.beats_a_check)
            .unwrap_or(0)
    }

    /// The beats since the last check; `0` for a thread not checked yet.
    const fn beats_since(&self, current: u64) -> u64 {
        if self.last_count == u64::MAX {
            0
        } else {
            current.saturating_sub(self.last_count)
        }
    }
}

/// How many checks a thread with no beat since the last one missed in the `slept` since
/// then: this one, or as many as `others`, the most checks' worth of beats another
/// thread made meanwhile, up to the whole `period`s slept.
fn checks_missed(slept: Duration, period: Duration, others: u64) -> u32 {
    let periods = slept.as_nanos() / period.as_nanos().max(1);
    u32::try_from(u128::from(others).min(periods))
        .unwrap_or(u32::MAX)
        .max(1)
}

/// Spawn the supervisor as a tokio task.
///
/// Monitors the given heartbeats and triggers shutdown if any thread
/// is detected as stalled.
#[must_use]
pub fn spawn(
    config: SupervisorConfig,
    threads: Vec<(String, Heartbeat)>,
    shutdown: ShutdownSignal,
) -> tokio::task::JoinHandle<()> {
    let monitored: Vec<MonitoredThread> = threads
        .into_iter()
        .map(|(name, hb)| MonitoredThread {
            name,
            heartbeat: hb,
            // Sentinel: u64::MAX ensures the first check always sees
            // "changed" (current=0 != MAX), preventing false-positive
            // stall detection during thread warmup.
            last_count: u64::MAX,
            stall_count: 0,
            beats_a_check: 0,
            learned_from: 0,
            beaten: Instant::now(),
        })
        .collect();

    tokio::spawn(supervisor_task(config, monitored, shutdown))
}

/// The supervisor's own late wakes, told of at most once per [`LATE_LOG_REST`].
#[derive(Debug, Default)]
struct LateWakes {
    told: Option<Instant>,
    /// Not told of since: how many, and the latest.
    untold: u32,
    worst: Duration,
}

impl LateWakes {
    /// Takes a wake `late` past its time at `now`. Returns how many to tell of now,
    /// with the latest among them, those kept back before included; `None` while the
    /// log rests.
    fn take(&mut self, now: Instant, late: Duration) -> Option<(u32, Duration)> {
        self.untold = self.untold.saturating_add(1);
        self.worst = self.worst.max(late);
        if self
            .told
            .is_some_and(|told| now.duration_since(told) < LATE_LOG_REST)
        {
            return None;
        }
        self.told = Some(now);
        Some((
            std::mem::take(&mut self.untold),
            std::mem::take(&mut self.worst),
        ))
    }
}

async fn supervisor_task(
    config: SupervisorConfig,
    mut monitored: Vec<MonitoredThread>,
    shutdown: ShutdownSignal,
) {
    let period = Duration::from_millis(config.check_interval_ms);
    let mut interval = tokio::time::interval(period);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut late_wakes = LateWakes::default();
    let mut due = Instant::now();
    let mut checked = due;
    let mut counts = vec![0; monitored.len()];
    let may_miss_starting =
        config
            .max_stall_count
            .max(checks_missed(STARTS_WITHIN, period, u64::MAX));

    tracing::info!(
        "Supervisor started (monitoring {} threads, interval={}ms)",
        monitored.len(),
        config.check_interval_ms,
    );

    loop {
        interval.tick().await;

        if shutdown.is_triggered() {
            break;
        }

        let now = Instant::now();
        let late = now.duration_since(due);
        due = now + period;
        if late > period * 2
            && let Some((times, worst)) = late_wakes.take(now, late)
        {
            tracing::warn!(
                "Supervisor woke {} ms late ({times} time(s) since last told): the host or \
                 the runtime was held up, not a thread alone",
                worst.as_millis()
            );
        }

        let slept = now.duration_since(checked);
        checked = now;
        let on_time = slept < period * 3 / 2;
        // A thread with no beat adds nothing to the most that another made.
        let mut others = 0;
        for (thread, count) in monitored.iter().zip(&mut counts) {
            *count = thread.heartbeat.count();
            others = others.max(thread.checks_beaten(*count, config.max_stall_count));
        }
        let missed = checks_missed(slept, period, others);

        for (thread, &current) in monitored.iter_mut().zip(&counts) {
            if on_time {
                let beats = thread.beats_since(current);
                thread.beats_a_check = thread.beats_a_check.max(beats);
                thread.learned_from = thread.learned_from.saturating_add(u32::from(beats > 0));
            }
            if current == thread.last_count {
                thread.stall_count = thread.stall_count.saturating_add(missed);
                let may_miss = if current == 0 {
                    may_miss_starting
                } else {
                    config.max_stall_count
                };
                if thread.stall_count >= may_miss {
                    let ms = now.duration_since(thread.beaten).as_millis();
                    let why = if current == 0 {
                        format!("{} did not start its cycles in {ms} ms", thread.name)
                    } else {
                        format!("{} made no cycle for {ms} ms", thread.name)
                    };
                    tracing::error!(
                        "Supervisor: {why} ({} consecutive misses) — triggering shutdown",
                        thread.stall_count,
                    );
                    shutdown.trigger_for(why);
                    return;
                }
                tracing::warn!(
                    "Thread '{}' heartbeat stall ({}/{})",
                    thread.name,
                    thread.stall_count,
                    may_miss,
                );
            } else {
                thread.stall_count = 0;
                thread.last_count = current;
                thread.beaten = now;
            }
        }
    }

    tracing::info!("Supervisor shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn healthy_threads_no_shutdown() {
        let shutdown = ShutdownSignal::new();
        let hb = Heartbeat::new();

        // Simulate heartbeats in background
        let hb_clone = hb.clone();
        let sd_clone = shutdown.clone();
        let beater = tokio::spawn(async move {
            loop {
                if sd_clone.is_triggered() {
                    break;
                }
                hb_clone.beat();
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        });

        let config = SupervisorConfig {
            check_interval_ms: 50,
            max_stall_count: 3,
        };

        let sup = spawn(config, vec![("test".into(), hb)], shutdown.clone());

        // Let it run for a while
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;

        // Should NOT have triggered shutdown
        assert!(!shutdown.is_triggered());

        shutdown.trigger();
        sup.await.unwrap();
        beater.await.unwrap();
    }

    #[tokio::test]
    async fn a_late_wake_past_the_last_count_is_still_taken() {
        let mut wakes = LateWakes {
            told: Some(Instant::now()),
            untold: u32::MAX,
            worst: Duration::ZERO,
        };
        assert_eq!(wakes.take(Instant::now(), Duration::ZERO), None);
    }

    /// A thread that never runs ends the process all the same, which says so.
    #[tokio::test(start_paused = true)]
    async fn a_thread_that_never_starts_is_given_up_on() {
        let shutdown = ShutdownSignal::new();
        let began = Instant::now();
        let threads = vec![("never".into(), Heartbeat::new())];
        spawn(SupervisorConfig::default(), threads, shutdown.clone())
            .await
            .unwrap();
        assert_eq!(began.elapsed(), STARTS_WITHIN);
        let why = crate::thread::Liveness::new(shutdown);
        assert_eq!(
            why.why_stopped(),
            Some("never did not start its cycles in 10000 ms")
        );
    }

    /// A thread the host lets start late has not stalled: it moves nothing yet, and it is
    /// watched like any other from its first cycle on.
    #[tokio::test(start_paused = true)]
    async fn a_thread_that_starts_late_is_not_stalled_until_it_ran() {
        let shutdown = ShutdownSignal::new();
        let (running, late) = (Heartbeat::new(), Heartbeat::new());
        let threads = vec![
            ("running".into(), running.clone()),
            ("late".into(), late.clone()),
        ];
        let sup = spawn(SupervisorConfig::default(), threads, shutdown.clone());
        let beats = async |ms: u64, with_late: bool| {
            for _ in 0..ms / 10 {
                tokio::time::sleep(Duration::from_millis(10)).await;
                running.beat();
                if with_late {
                    late.beat();
                }
            }
        };
        beats(3_000, false).await;
        let why = crate::thread::Liveness::new(shutdown.clone());
        assert_eq!(why.why_stopped(), None, "it only started late");
        beats(1_000, true).await;
        assert!(!shutdown.is_triggered());
        beats(1_500, false).await;
        assert!(shutdown.is_triggered(), "it ran, and stopped");
        sup.await.unwrap();
    }

    #[tokio::test]
    async fn stalled_thread_triggers_shutdown() {
        let shutdown = ShutdownSignal::new();
        let hb = Heartbeat::new();
        // It ran once and stalled.
        hb.beat();

        let config = SupervisorConfig {
            check_interval_ms: 20,
            max_stall_count: 3,
        };

        let sup = spawn(config, vec![("stalled".into(), hb)], shutdown.clone());

        // Wait for detection
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;

        assert!(
            shutdown.is_triggered(),
            "supervisor should have triggered shutdown"
        );

        sup.await.unwrap();
    }

    /// Beats `hb` every 10 ms for `ms`, as a thread that runs does.
    async fn beating(hb: &Heartbeat, ms: u64) {
        for _ in 0..ms / 10 {
            hb.beat();
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// A supervisor held up for 1.5 s stops no robot whose threads run: neither when
    /// it was held up alone while they beat on, nor when the whole process stood
    /// still and they beat again as it goes on.
    #[tokio::test(start_paused = true)]
    async fn a_supervisor_that_wakes_late_takes_no_running_thread_for_stalled() {
        for beat_on in [true, false] {
            let shutdown = ShutdownSignal::new();
            let hb = Heartbeat::new();
            let _supervising = spawn(
                SupervisorConfig::default(),
                vec![("runs".into(), hb.clone())],
                shutdown.clone(),
            );
            beating(&hb, 500).await;

            if beat_on {
                hb.beat();
            }
            tokio::time::advance(Duration::from_millis(1_500)).await;
            // The supervisor looks before the thread beats again.
            tokio::task::yield_now().await;
            beating(&hb, 2_000).await;
            assert!(!shutdown.is_triggered(), "beat on meanwhile: {beat_on}");
            shutdown.trigger();
        }
    }

    /// A thread that does stall is still found within about a second of the
    /// supervisor going on, however late that was.
    #[tokio::test(start_paused = true)]
    async fn a_thread_that_stalls_is_found_in_a_second_after_a_late_wake() {
        let shutdown = ShutdownSignal::new();
        let hb = Heartbeat::new();
        let supervising = spawn(
            SupervisorConfig::default(),
            vec![("stalls".into(), hb.clone())],
            shutdown.clone(),
        );
        beating(&hb, 500).await;

        tokio::time::advance(Duration::from_millis(1_500)).await;
        let on = Instant::now();
        tokio::time::timeout(Duration::from_secs(5), supervising)
            .await
            .expect("the stalled thread is found")
            .unwrap();
        assert!(shutdown.is_triggered());
        let took = on.elapsed();
        assert!(
            (Duration::from_millis(700)..=Duration::from_millis(1_100)).contains(&took),
            "found after {took:?}"
        );
    }

    /// A supervisor that keeps waking a second late finds a thread that stalls while
    /// another runs on by its second such wake, not its fifth: the other's beats tell
    /// that the time passed for the threads too.
    #[tokio::test(start_paused = true)]
    async fn a_supervisor_that_keeps_waking_late_finds_a_stalled_thread_by_the_others() {
        let shutdown = ShutdownSignal::new();
        let (stalls, runs) = (Heartbeat::new(), Heartbeat::new());
        let supervising = spawn(
            SupervisorConfig::default(),
            vec![
                ("stalls".into(), stalls.clone()),
                ("runs".into(), runs.clone()),
            ],
            shutdown.clone(),
        );
        for _ in 0..150 {
            stalls.beat();
            beating(&runs, 10).await;
        }

        let from = Instant::now();
        while !shutdown.is_triggered() && from.elapsed() < Duration::from_secs(10) {
            for _ in 0..100 {
                runs.beat();
            }
            tokio::time::advance(Duration::from_secs(1)).await;
            tokio::task::yield_now().await;
        }
        assert!(
            from.elapsed() <= Duration::from_secs(2),
            "found after {:?}",
            from.elapsed()
        );
        supervising.await.unwrap();
    }

    /// A process that stood still and goes on stops no robot, though one thread gets to
    /// run before the other and before the supervisor looks: a few beats are no sign
    /// that the time passed for the threads. The other last beat before a check that found
    /// it silent already.
    #[tokio::test(start_paused = true)]
    async fn a_thread_that_runs_first_after_the_process_stood_still_condemns_no_other() {
        let shutdown = ShutdownSignal::new();
        let (second, first) = (Heartbeat::new(), Heartbeat::new());
        let _supervising = spawn(
            SupervisorConfig::default(),
            vec![
                ("second".into(), second.clone()),
                ("first".into(), first.clone()),
            ],
            shutdown.clone(),
        );
        for _ in 0..10 {
            for _ in 0..50 {
                second.beat();
                beating(&first, 10).await;
            }
            beating(&first, 200).await;
            for _ in 0..5 {
                first.beat();
            }
            tokio::time::advance(Duration::from_millis(1_200)).await;
            tokio::task::yield_now().await;
            assert!(!shutdown.is_triggered());
        }
        shutdown.trigger();
    }

    /// What a thread beats in a check is not known from its first ones: beside one that has
    /// barely started, a few beats after the process stood still would look like many
    /// checks, and stop a robot whose threads run.
    #[tokio::test(start_paused = true)]
    async fn a_first_check_with_hardly_a_beat_condemns_no_thread_after_a_stall() {
        let shutdown = ShutdownSignal::new();
        let (second, first) = (Heartbeat::new(), Heartbeat::new());
        let _supervising = spawn(
            SupervisorConfig::default(),
            vec![
                ("second".into(), second.clone()),
                ("first".into(), first.clone()),
            ],
            shutdown.clone(),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        first.beat();
        second.beat();
        tokio::time::sleep(Duration::from_millis(110)).await;
        for _ in 0..5 {
            first.beat();
        }
        tokio::time::advance(Duration::from_millis(1_200)).await;
        tokio::task::yield_now().await;
        assert!(!shutdown.is_triggered());
        shutdown.trigger();
    }

    /// Nor is it known of a thread that starts late, however long another has run: its few
    /// beats after the host stood still condemn no thread that runs.
    #[tokio::test(start_paused = true)]
    async fn a_thread_that_starts_late_condemns_no_other_after_a_stall() {
        let shutdown = ShutdownSignal::new();
        let (runs, late) = (Heartbeat::new(), Heartbeat::new());
        let _supervising = spawn(
            SupervisorConfig::default(),
            vec![("runs".into(), runs.clone()), ("late".into(), late.clone())],
            shutdown.clone(),
        );
        beating(&runs, 1_190).await;
        late.beat();
        beating(&runs, 20).await;
        for _ in 0..5 {
            late.beat();
        }
        tokio::time::advance(Duration::from_millis(1_250)).await;
        tokio::task::yield_now().await;
        assert!(!shutdown.is_triggered());
        shutdown.trigger();
    }

    /// A late wake counts as many checks as another thread's beats fill, but never more
    /// than the time slept holds nor less than the one it makes.
    #[test]
    fn a_late_wake_counts_the_checks_another_threads_beats_fill() {
        let ms = Duration::from_millis;
        assert_eq!(checks_missed(ms(1_200), ms(200), 0), 1);
        assert_eq!(checks_missed(ms(1_200), ms(200), 3), 3);
        assert_eq!(checks_missed(ms(1_200), ms(200), 9), 6);
        assert_eq!(checks_missed(ms(210), ms(200), 2), 1);
    }

    /// Late wakes are told of at once and then rest: the next word, a rest later,
    /// carries those kept back and the latest of them.
    #[tokio::test(start_paused = true)]
    async fn late_wakes_are_told_of_once_a_rest() {
        let ms = Duration::from_millis;
        let mut wakes = LateWakes::default();
        assert_eq!(wakes.take(Instant::now(), ms(500)), Some((1, ms(500))));
        tokio::time::advance(LATE_LOG_REST / 2).await;
        assert_eq!(wakes.take(Instant::now(), ms(900)), None);
        assert_eq!(wakes.take(Instant::now(), ms(600)), None);
        tokio::time::advance(LATE_LOG_REST / 2).await;
        assert_eq!(wakes.take(Instant::now(), ms(700)), Some((3, ms(900))));
    }
}
