//! Whether the robot's real-time threads keep running late, judged off the
//! real-time path into `RT_TICKS_LATE`.
//!
//! Each thread counts its own ticks that run past their period as it ticks
//! ([`TickStats`]); this reads the counts once a [`PERIOD`] and keeps the last
//! [`WINDOW`] readings. [`LATE_SECONDS`] or more of them with a thread running late
//! raise the alarm: the loops keep missing their periods, and a safety or control
//! loop that runs late reacts late, so the robot slows by the alarm's grade. One
//! stall of the host on its own, every thread late at once and then on time again,
//! is a line in the log and no alarm, as the robot cannot see a one-off end. The
//! alarm clears once every thread has kept its period for [`QUIET`] readings in a
//! row. Each change is logged with the threads behind it, and the alarm reaches
//! the fleet with the same as its params ([`raised_params`]). See ADR-079.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use probe_robot::alarm::codes;
use probe_runtime::tick_stats::TickStats;

use crate::alarm_params::AlarmParams;

/// How often the threads' counts are read.
pub const PERIOD: Duration = Duration::from_secs(1);
/// How many of the last readings are looked back over.
pub const WINDOW: usize = 10;
/// How many readings within [`WINDOW`] with a thread running late raise the alarm.
pub const LATE_SECONDS: usize = 2;
/// How many readings in a row with every thread on time clear it.
pub const QUIET: usize = 30;

/// The threads read, by name.
pub type Threads = Vec<(String, Arc<TickStats>)>;

/// What a reading changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The threads keep running late: the alarm stands from now.
    Raised,
    /// A thread ran late in this reading alone so far: no alarm.
    Stalled,
    /// Every thread has kept its period long enough: the alarm clears.
    Cleared,
}

/// Judges the threads' lateness from their overrun counts, one reading at a time.
#[derive(Debug)]
pub struct RtLate {
    /// Each thread's count at the last reading.
    seen: Vec<u64>,
    /// The overruns of each reading in the window, oldest first: per thread, the
    /// ticks that ran late since the reading before.
    window: VecDeque<Vec<u64>>,
    /// Readings in a row with every thread on time.
    quiet: usize,
    late: bool,
}

impl RtLate {
    /// A judge that counts from `totals`, each thread's overruns so far: what ran
    /// late before it started, starting up among it, is not held against the threads.
    #[must_use]
    pub fn new(totals: &[u64]) -> Self {
        Self {
            seen: totals.to_vec(),
            window: VecDeque::with_capacity(WINDOW),
            quiet: 0,
            late: false,
        }
    }

    /// Whether the alarm stands.
    #[must_use]
    pub fn late(&self) -> bool {
        self.late
    }

    /// Takes a reading of `totals`, each thread's overruns so far in the order the
    /// judge was made with. A count that went down, its stats reset, counts from
    /// where it stands now.
    pub fn read(&mut self, totals: &[u64]) -> Option<Change> {
        let reading: Vec<u64> = totals
            .iter()
            .enumerate()
            .map(|(i, &total)| total.saturating_sub(self.seen.get(i).copied().unwrap_or(0)))
            .collect();
        self.seen = totals.to_vec();
        let ran_late = reading.iter().any(|&n| n > 0);
        if self.window.len() == WINDOW {
            self.window.pop_front();
        }
        self.window.push_back(reading);
        self.quiet = if ran_late { 0 } else { self.quiet + 1 };
        let late_readings = self
            .window
            .iter()
            .filter(|r| r.iter().any(|&n| n > 0))
            .count();
        if !self.late && late_readings >= LATE_SECONDS {
            self.late = true;
            Some(Change::Raised)
        } else if self.late && self.quiet >= QUIET {
            self.late = false;
            Some(Change::Cleared)
        } else if !self.late && ran_late {
            Some(Change::Stalled)
        } else {
            None
        }
    }

    /// Each thread's overruns within the window, by its place in the readings.
    #[must_use]
    pub fn in_window(&self) -> Vec<u64> {
        let mut sums = vec![0; self.seen.len()];
        for reading in &self.window {
            for (sum, n) in sums.iter_mut().zip(reading) {
                *sum += n;
            }
        }
        sums
    }
}

/// The params `RT_TICKS_LATE` is raised with: `threads`, each thread that ran
/// late in the window with how many of its ticks did (`control 3, safety 1`);
/// `window_s`, the window in s; and `woke_ms`, the latest any of them has woken
/// so far, in ms to a tenth. `late` is each thread's count in the window, in the
/// order of `threads`.
#[must_use]
pub fn raised_params(threads: &Threads, late: &[u64]) -> BTreeMap<String, String> {
    let behind: Vec<_> = threads.iter().zip(late).filter(|(_, n)| **n > 0).collect();
    let woke_us = behind
        .iter()
        .map(|((_, stats), _)| stats.summary().wake.max_us)
        .max()
        .unwrap_or(0);
    let names = behind
        .iter()
        .map(|((name, _), n)| format!("{name} {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    BTreeMap::from([
        ("threads".to_owned(), names),
        ("window_s".to_owned(), WINDOW.to_string()),
        (
            "woke_ms".to_owned(),
            format!("{:.1}", Duration::from_micros(woke_us).as_secs_f64() * 1e3),
        ),
    ])
}

/// Reads `threads` every [`PERIOD`] and hands `set` whether the alarm stands,
/// logging each change with the threads that ran late in the window and the
/// latest each has woken so far. As it raises the alarm it sets its
/// [`raised_params`] in `params` first, so the alarm reaches the fleet with them.
pub async fn watch(threads: Threads, params: AlarmParams, set: impl Fn(bool)) {
    let totals = |threads: &Threads| -> Vec<u64> {
        threads.iter().map(|(_, stats)| stats.overruns()).collect()
    };
    let mut judge = RtLate::new(&totals(&threads));
    let mut every = tokio::time::interval(PERIOD);
    // A runtime held up past a reading takes the next one a period on, not a burst
    // of readings that would squeeze the window.
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        let Some(change) = judge.read(&totals(&threads)) else {
            set(judge.late());
            continue;
        };
        let behind = || {
            threads
                .iter()
                .zip(judge.in_window())
                .filter(|(_, n)| *n > 0)
                .map(|((name, stats), n)| {
                    let woke = Duration::from_micros(stats.summary().wake.max_us);
                    format!("{name} {n} late, woke up to {woke:.1?} late so far")
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        match change {
            Change::Raised => {
                params.set(
                    codes::RT_TICKS_LATE,
                    raised_params(&threads, &judge.in_window()),
                );
                tracing::warn!(
                    threads = %behind(),
                    window_s = WINDOW,
                    "the real-time threads keep running late: RT_TICKS_LATE raised"
                );
            }
            Change::Stalled => tracing::info!(
                threads = %behind(),
                "a real-time thread ran late once; no alarm unless it happens again"
            ),
            Change::Cleared => tracing::info!(
                quiet_s = QUIET,
                "the real-time threads kept their periods: RT_TICKS_LATE cleared"
            ),
        }
        set(judge.late());
    }
}

#[cfg(test)]
mod tests;
