//! The fleet loop's tick timing, phase by phase, written to a file for whoever
//! measures the fleet: `FLEET_TICK_REPORT=<path>` makes `fleet-serve` rewrite it
//! every [`PERIOD`].
//!
//! The file is one JSON object, `{"phases": [{"name": …, "interval_us": …,
//! "ticks": …, "overruns": …, "wake": {…}, "exec": {…}, "response": {…}}]}`, each
//! spread in µs with its sample count, maximum and percentiles. `loop` is one
//! pass of the loop: its wake is how late the sleep ended, its exec the pass's
//! work, its response the two together, and an overrun a pass whose work
//! outlasted the period. Every other phase is one part of a pass and fills exec
//! alone. `tick` and the core's phases run more than once in a pass when the
//! clock runs fast, so their tick counts can exceed the loop's.
//!
//! With no report asked for, nothing is timed: a [`Lap`] started without
//! [`TickTimes`] reads no clock.
//!
//! The file is replaced whole, through a file beside it, so a reader never sees
//! half of one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_clock::tick_stats::{TickStats, TickSummary};

/// How often the file is rewritten while the fleet runs.
pub const PERIOD: Duration = Duration::from_secs(1);

/// The environment variable naming the file. It differs from the robot's
/// `PROBE_TICK_REPORT` so a stack that hands one environment to every process
/// does not have the two write the same file.
pub const ENV: &str = "FLEET_TICK_REPORT";

/// A part of the fleet loop's pass that is timed on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// One whole pass, from the end of its sleep to the end of its fan-out.
    Loop,
    /// The console and Solution commands applied between ticks.
    Commands,
    /// One whole runtime tick: the core's decision, delivery to the robots and
    /// the wait for their answers.
    Tick,
    /// The core's decision for one tick.
    Core,
    /// The core's traffic step, zone arbitration included.
    Traffic,
    /// The core's energy step: charge cycles advanced and started.
    Energy,
    /// The core's allocation of tasks to robots.
    Allocate,
    /// The core's search for wait nodes: idle robots in the way moved aside and
    /// charged robots sent off their chargers.
    WaitNodes,
    /// The tick holding dispatches until the ledger has their orders.
    LedgerHold,
    /// The tick waiting for the robots to answer the tasks it sent.
    Answers,
    /// The orders that changed offered to the ledger writer after the ticks.
    LedgerOffer,
    /// The frame built, encoded and handed to the console, the recorder, the
    /// event stream and the ops index.
    Fanout,
}

impl Phase {
    /// Every phase, in the order the file lists them.
    pub const ALL: [Self; 12] = [
        Self::Loop,
        Self::Commands,
        Self::Tick,
        Self::Core,
        Self::Traffic,
        Self::Energy,
        Self::Allocate,
        Self::WaitNodes,
        Self::LedgerHold,
        Self::Answers,
        Self::LedgerOffer,
        Self::Fanout,
    ];

    /// The phase's name in the file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Loop => "loop",
            Self::Commands => "commands",
            Self::Tick => "tick",
            Self::Core => "core",
            Self::Traffic => "core.traffic",
            Self::Energy => "core.energy",
            Self::Allocate => "core.allocate",
            Self::WaitNodes => "core.wait_nodes",
            Self::LedgerHold => "ledger_hold",
            Self::Answers => "answers",
            Self::LedgerOffer => "ledger_offer",
            Self::Fanout => "fanout",
        }
    }
}

/// What every phase of the fleet loop has recorded. See the module
/// documentation.
#[derive(Debug)]
pub struct TickTimes {
    /// One per [`Phase::ALL`], on the heap: a dozen histograms are over a
    /// hundred KB, and built as an array they overflow the main thread's stack
    /// in a debug build.
    phases: Box<[TickStats]>,
}

impl TickTimes {
    /// Times with nothing recorded, for a loop that ticks every `interval` at
    /// the clock's normal rate.
    #[must_use]
    pub fn new(interval: Duration) -> Self {
        Self {
            phases: Phase::ALL
                .iter()
                .map(|_| {
                    let stats = TickStats::new();
                    stats.set_interval(interval);
                    stats
                })
                .collect(),
        }
    }

    /// Records one run of `phase` that took `took`.
    pub fn record(&self, phase: Phase, took: Duration) {
        self.phases[phase as usize].ticked(took, None, false);
    }

    /// Records one pass of the loop that woke `late` past the end of its sleep
    /// and whose work took `work`, against the `period` it sleeps between
    /// passes.
    pub fn pass(&self, late: Duration, work: Duration, period: Duration) {
        let stats = &self.phases[Phase::Loop as usize];
        stats.woke(late);
        stats.ticked(work, Some(late + work), work > period);
    }

    /// What `phase` has recorded so far.
    #[must_use]
    pub fn summary(&self, phase: Phase) -> TickSummary {
        self.phases[phase as usize].summary()
    }

    /// Writes what every phase has recorded to `path`.
    ///
    /// # Errors
    /// The file or the one beside it cannot be written or renamed.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let phases = Phase::ALL
            .iter()
            .map(|phase| {
                let mut entry = serde_json::to_value(self.summary(*phase))?;
                entry["name"] = phase.name().into();
                Ok(entry)
            })
            .collect::<Result<Vec<_>, serde_json::Error>>()
            .map_err(std::io::Error::other)?;
        let json = serde_json::to_vec_pretty(&serde_json::json!({ "phases": phases }))
            .map_err(std::io::Error::other)?;
        let mut next = path.as_os_str().to_owned();
        next.push(".next");
        let next = PathBuf::from(next);
        std::fs::write(&next, json)?;
        std::fs::rename(&next, path)
    }
}

/// One timed run of a phase: started where the phase begins, ended where it
/// ends. Started without [`TickTimes`], it reads no clock and records nothing.
#[must_use = "a lap records nothing until it is ended"]
pub struct Lap(Option<(Arc<TickTimes>, Instant)>);

impl Lap {
    /// Starts timing, when `times` asks for it.
    pub fn start(times: Option<&Arc<TickTimes>>) -> Self {
        Self(times.map(|times| (Arc::clone(times), Instant::now())))
    }

    /// Records the time since the start as one run of `phase`.
    pub fn end(self, phase: Phase) {
        if let Some((times, started)) = self.0 {
            times.record(phase, started.elapsed());
        }
    }
}

/// The file `FLEET_TICK_REPORT` names; `None` when it is unset or empty.
#[must_use]
pub fn path_from_env() -> Option<PathBuf> {
    std::env::var_os(ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Rewrites `path` every [`PERIOD`] until the task is dropped. A write that fails
/// is logged once, and the task keeps trying.
#[must_use = "dropping the handle leaves the task running; abort it to stop the writes"]
pub fn spawn(path: PathBuf, times: Arc<TickTimes>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(PERIOD);
        let mut failed = false;
        loop {
            ticker.tick().await;
            match times.write(&path) {
                Ok(()) => failed = false,
                Err(e) if !failed => {
                    failed = true;
                    tracing::warn!("tick report: cannot write {}: {e}", path.display());
                }
                Err(_) => {}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_each_phase_with_its_spreads() {
        let times = Arc::new(TickTimes::new(Duration::from_millis(200)));
        times.pass(
            Duration::from_micros(300),
            Duration::from_millis(250),
            Duration::from_millis(200),
        );
        let lap = Lap::start(Some(&times));
        lap.end(Phase::Traffic);
        let dir = std::env::temp_dir().join(format!("fleet-tick-report-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ticks.json");

        times.write(&path).unwrap();
        let read: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let phases = read["phases"].as_array().unwrap();
        assert_eq!(phases.len(), Phase::ALL.len());
        let pass = &phases[0];
        assert_eq!(pass["name"], "loop");
        assert_eq!(pass["interval_us"], 200_000);
        assert_eq!(pass["ticks"], 1);
        assert_eq!(pass["overruns"], 1, "the work outlasted the period");
        assert_eq!(pass["wake"]["max_us"], 300);
        assert_eq!(pass["response"]["max_us"], 250_300);
        let traffic = phases.iter().find(|p| p["name"] == "core.traffic").unwrap();
        assert_eq!(traffic["ticks"], 1);
        assert_eq!(traffic["wake"]["samples"], 0);
        assert!(!dir.join("ticks.json.next").exists(), "replaced whole");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
