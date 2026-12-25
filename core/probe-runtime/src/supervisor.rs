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

use std::time::Duration;

use tokio::time::Instant;

use crate::thread::{Heartbeat, ShutdownSignal};

/// How long a late wake logged keeps the next ones out of the log.
const LATE_LOG_REST: Duration = Duration::from_mins(1);

/// Supervisor configuration.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// How often to check heartbeats (ms). Default: 200.
    pub check_interval_ms: u64,
    /// How many consecutive stalls before declaring failure. Default: 5.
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
        self.untold += 1;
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

        for thread in &mut monitored {
            let current = thread.heartbeat.count();
            if current == thread.last_count {
                thread.stall_count += 1;
                if thread.stall_count >= config.max_stall_count {
                    tracing::error!(
                        "Thread '{}' stalled ({} consecutive misses) — triggering shutdown",
                        thread.name,
                        thread.stall_count,
                    );
                    shutdown.trigger();
                    return;
                }
                tracing::warn!(
                    "Thread '{}' heartbeat stall ({}/{})",
                    thread.name,
                    thread.stall_count,
                    config.max_stall_count,
                );
            } else {
                thread.stall_count = 0;
                thread.last_count = current;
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
    async fn stalled_thread_triggers_shutdown() {
        let shutdown = ShutdownSignal::new();
        let hb = Heartbeat::new();
        // Don't beat — simulate a stalled thread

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
