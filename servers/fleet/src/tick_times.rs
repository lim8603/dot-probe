//! The fleet loop's tick timing, phase by phase, written to a file for whoever
//! measures the fleet: `FLEET_TICK_REPORT=<path>` makes `fleet-serve` rewrite it
//! every [`PERIOD`].
//!
//! The file is one JSON object, `{"phases": [{"name": …, "interval_us": …,
//! "ticks": …, "overruns": …, "wake": {…}, "exec": {…}, "response": {…}}],
//! "window_secs": …, "window": {"index": …, "phases": […]}}`, each spread in µs
//! with its sample count, maximum and percentiles. `phases` holds everything
//! since the start. `window` holds the last whole [`WINDOW`] alone, numbered from
//! 1, and is `null` until the first one closes: percentiles since the start
//! cannot be taken apart, so a run that changes its load part way (a deadlock,
//! a held intake) is read window by window.
//!
//! `loop` is one pass of the loop: its wake is how late it woke past the
//! deadline it slept to, its exec the pass's work, its response the two
//! together, and an overrun a pass whose work outlasted the period. Every other
//! phase is one part of a pass and fills exec alone. `tick` and the core's
//! phases run more than once in a pass when the clock runs fast, so their tick
//! counts can exceed the loop's.
//!
//! With no report asked for, nothing is timed: a [`Lap`] started without
//! [`TickTimes`] reads no clock.
//!
//! The file is replaced whole, through a file beside it, so a reader never sees
//! half of one.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use probe_clock::tick_stats::{TickStats, TickSummary};

/// How often the file is rewritten while the fleet runs.
pub const PERIOD: Duration = Duration::from_secs(1);

/// How long each window the file reports on its own lasts.
pub const WINDOW: Duration = Duration::from_mins(1);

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
    /// Within the core, before the orders: handovers, the robots' reports and
    /// alarms folded in, doors, the world swap, spots, off-network and lost links.
    CoreReports,
    /// Within the reports: each robot's readiness judged and its handover
    /// planned. Each part below is part of `core.reports` too.
    ReportsHandover,
    /// Within the reports: what each robot says of its task set against what
    /// the fleet holds.
    ReportsReconcile,
    /// Within the reports: the robots' alarms folded in, doors watched, and
    /// each report checked against the state it claims.
    ReportsAlarms,
    /// Within the reports: a reserved world put in, where each robot stands
    /// read, robots off the network and lost links found, readiness signalled.
    ReportsPlaces,
    /// Within the core: orders taken in, withdrawals, and orders past their
    /// payload's deadline.
    CoreOrders,
    /// Within the core: the robots' task events applied, tripped robots' work
    /// failed, holds learned and watched.
    CoreEvents,
    /// Within the core: the routes a restart lost taken back.
    CoreRoutes,
    /// The core's traffic step, zone arbitration included.
    Traffic,
    /// Within the traffic step, where each robot is read on the network for
    /// the drive shadow: its time is part of `core.traffic`'s too.
    Shadow,
    /// Within the traffic step, before the drive shadow: the releases lost to a
    /// restart taken back, and how far each robot is along its route with the
    /// nodes it holds. Each traffic part below is part of `core.traffic` too.
    TrafficProgress,
    /// Within the traffic step: the zones each robot stands in and the turn it
    /// asks for, put in the order they are taken, with the robots resumed that
    /// ask for nothing.
    TrafficRequests,
    /// Within the traffic step: each robot's turn taken, zones and nodes
    /// granted or held.
    TrafficTurns,
    /// Within the traffic step: the verdicts turned into pauses, resumes and
    /// grant events, and the waits recorded.
    TrafficVerdicts,
    /// Within the traffic step: the robots the drive shadow holds paused.
    TrafficShadowPause,
    /// Within the traffic step: the speed caps worked out for the robots held
    /// short of another's way, and those the robots did not get sent again.
    SpeedCap,
    /// Within the traffic step: holds sent again to robots that do not hold
    /// still, and releases sent again.
    TrafficReassert,
    /// Within the traffic step: the rings among the waits found.
    TrafficRings,
    /// Within the traffic step: robots let go that do not set off watched.
    TrafficStalls,
    /// The core's energy step: charge cycles advanced and started.
    Energy,
    /// Within the core, after the energy step: the alarms for robots kept
    /// waiting for a charger and for charges in trouble.
    ChargeSignals,
    /// Within the core: idle robots a reserved world would leave off the
    /// network moved onto it before the swap.
    Park,
    /// The core's reading of what stands in the way of routes, taken every
    /// few seconds.
    Congestion,
    /// The core's allocation of tasks to robots.
    Allocate,
    /// Within the allocation: the tasks gathered and filtered, and the work
    /// pinned to a robot given out. Each allocation part is part of
    /// `core.allocate` too.
    AllocateViews,
    /// Within the allocation: unstarted work held back, the robots gathered,
    /// and how soon each robot would finish each task estimated.
    AllocateEstimate,
    /// Within the allocation: the scheduler's choice.
    AllocateSchedule,
    /// Within the allocation: the choices turned into dispatches with their
    /// routes, work offered elsewhere, held robots given work and what is held
    /// back judged.
    AllocateDispatch,
    /// The core's search for wait nodes: idle robots in the way moved aside and
    /// charged robots sent off their chargers.
    WaitNodes,
    /// Within the core, after the wait nodes: the way cleared, robots called back
    /// from waiting, refused dispatches paced, software updates watched and each
    /// dispatch's load set.
    CoreAfter,
    /// Within the core's after part: the way cleared, robots turned off
    /// switched-off links, sent round, made to give way and taken back. Each
    /// part below is part of `core.after` too.
    AfterClear,
    /// Within the core's after part: robots on their way to a wait node called
    /// back for work.
    AfterCallBack,
    /// Within the core's after part: charging robots let go for work no other
    /// robot can take.
    AfterReleaseCharging,
    /// Within the core's after part: refused dispatches paced, software updates
    /// watched and each dispatch's load set.
    AfterRest,
    /// The tick holding dispatches until the ledger has their orders.
    LedgerHold,
    /// The tick waiting for the robots to answer the tasks it sent.
    Answers,
    /// The orders that changed offered to the ledger writer after the ticks.
    LedgerOffer,
    /// The frame built, encoded and handed to the console, the recorder, the
    /// event stream and the ops index.
    Fanout,
    /// Within the fan-out: the tick's events taken and named, and the frame
    /// built from the runtime. Each fan-out part is part of `fanout` too.
    FanoutBuild,
    /// Within the fan-out: the frame encoded as the text every reader shares.
    FanoutEncode,
    /// Within the fan-out: the tick's events and its frame batched and handed
    /// to the rewind recorder and the event stream.
    FanoutRecord,
    /// Within the fan-out: the events handed to the ops index, and the frame
    /// to the console sockets and the in-process readers.
    FanoutSend,
}

impl Phase {
    /// Every phase, in the order the file lists them.
    pub const ALL: [Self; 46] = [
        Self::Loop,
        Self::Commands,
        Self::Tick,
        Self::Core,
        Self::CoreReports,
        Self::ReportsHandover,
        Self::ReportsReconcile,
        Self::ReportsAlarms,
        Self::ReportsPlaces,
        Self::CoreOrders,
        Self::CoreEvents,
        Self::CoreRoutes,
        Self::Traffic,
        Self::Shadow,
        Self::TrafficProgress,
        Self::TrafficRequests,
        Self::TrafficTurns,
        Self::TrafficVerdicts,
        Self::TrafficShadowPause,
        Self::SpeedCap,
        Self::TrafficReassert,
        Self::TrafficRings,
        Self::TrafficStalls,
        Self::Energy,
        Self::ChargeSignals,
        Self::Park,
        Self::Congestion,
        Self::Allocate,
        Self::AllocateViews,
        Self::AllocateEstimate,
        Self::AllocateSchedule,
        Self::AllocateDispatch,
        Self::WaitNodes,
        Self::CoreAfter,
        Self::AfterClear,
        Self::AfterCallBack,
        Self::AfterReleaseCharging,
        Self::AfterRest,
        Self::LedgerHold,
        Self::Answers,
        Self::LedgerOffer,
        Self::Fanout,
        Self::FanoutBuild,
        Self::FanoutEncode,
        Self::FanoutRecord,
        Self::FanoutSend,
    ];

    /// The phase's name in the file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Loop => "loop",
            Self::Commands => "commands",
            Self::Tick => "tick",
            Self::Core => "core",
            Self::CoreReports => "core.reports",
            Self::ReportsHandover => "core.reports.handover",
            Self::ReportsReconcile => "core.reports.reconcile",
            Self::ReportsAlarms => "core.reports.alarms",
            Self::ReportsPlaces => "core.reports.places",
            Self::CoreOrders => "core.orders",
            Self::CoreEvents => "core.events",
            Self::CoreRoutes => "core.routes",
            Self::Traffic => "core.traffic",
            Self::Shadow => "core.traffic.shadow",
            Self::TrafficProgress => "core.traffic.progress",
            Self::TrafficRequests => "core.traffic.requests",
            Self::TrafficTurns => "core.traffic.turns",
            Self::TrafficVerdicts => "core.traffic.verdicts",
            Self::TrafficShadowPause => "core.traffic.shadow_pause",
            Self::SpeedCap => "core.traffic.speed_cap",
            Self::TrafficReassert => "core.traffic.reassert",
            Self::TrafficRings => "core.traffic.rings",
            Self::TrafficStalls => "core.traffic.stalls",
            Self::Energy => "core.energy",
            Self::ChargeSignals => "core.charge_signals",
            Self::Park => "core.park",
            Self::Congestion => "core.congestion",
            Self::Allocate => "core.allocate",
            Self::AllocateViews => "core.allocate.views",
            Self::AllocateEstimate => "core.allocate.estimate",
            Self::AllocateSchedule => "core.allocate.schedule",
            Self::AllocateDispatch => "core.allocate.dispatch",
            Self::WaitNodes => "core.wait_nodes",
            Self::CoreAfter => "core.after",
            Self::AfterClear => "core.after.clear",
            Self::AfterCallBack => "core.after.call_back",
            Self::AfterReleaseCharging => "core.after.release_charging",
            Self::AfterRest => "core.after.rest",
            Self::LedgerHold => "ledger_hold",
            Self::Answers => "answers",
            Self::LedgerOffer => "ledger_offer",
            Self::Fanout => "fanout",
            Self::FanoutBuild => "fanout.build",
            Self::FanoutEncode => "fanout.encode",
            Self::FanoutRecord => "fanout.record",
            Self::FanoutSend => "fanout.send",
        }
    }
}

/// What every phase of the fleet loop has recorded. See the module
/// documentation.
#[derive(Debug)]
pub struct TickTimes {
    /// Everything since the start, one per [`Phase::ALL`]. On the heap: a score
    /// of histograms are well over a hundred KB, and built as an array they
    /// overflow the main thread's stack in a debug build.
    phases: Box<[TickStats]>,
    /// The window still open, one per [`Phase::ALL`].
    open: Box<[TickStats]>,
    /// The last window closed, by its number from 1, and what each phase
    /// recorded in it.
    closed: Mutex<Option<(u64, Vec<TickSummary>)>>,
}

impl TickTimes {
    /// Times with nothing recorded, for a loop that ticks every `interval` at
    /// the clock's normal rate.
    #[must_use]
    pub fn new(interval: Duration) -> Self {
        let stats = || {
            Phase::ALL
                .iter()
                .map(|_| {
                    let stats = TickStats::new();
                    stats.set_interval(interval);
                    stats
                })
                .collect()
        };
        Self {
            phases: stats(),
            open: stats(),
            closed: Mutex::new(None),
        }
    }

    /// Records one run of `phase` that took `took`.
    pub fn record(&self, phase: Phase, took: Duration) {
        for stats in [&self.phases, &self.open] {
            stats[phase as usize].ticked(took, None, false);
        }
    }

    /// Records one pass of the loop that woke `late` past the deadline it slept
    /// to and whose work took `work`, against the `period` between deadlines.
    pub fn pass(&self, late: Duration, work: Duration, period: Duration) {
        for stats in [&self.phases, &self.open] {
            let stats = &stats[Phase::Loop as usize];
            stats.woke(late);
            stats.ticked(work, Some(late + work), work > period);
        }
    }

    /// What `phase` has recorded since the start.
    #[must_use]
    pub fn summary(&self, phase: Phase) -> TickSummary {
        self.phases[phase as usize].summary()
    }

    /// Closes the open window: what it recorded becomes the last window, and a
    /// new one opens empty.
    pub fn close_window(&self) {
        let phases = self.open.iter().map(TickStats::summary).collect();
        for stats in &self.open {
            stats.reset();
        }
        let mut closed = self.closed.lock().unwrap_or_else(PoisonError::into_inner);
        let index = closed.as_ref().map_or(1, |(index, _)| index + 1);
        *closed = Some((index, phases));
    }

    /// Writes what every phase has recorded to `path`.
    ///
    /// # Errors
    /// The file or the one beside it cannot be written or renamed.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let named = |summaries: &mut dyn Iterator<Item = TickSummary>| {
            Phase::ALL
                .iter()
                .zip(summaries)
                .map(|(phase, summary)| {
                    let mut entry = serde_json::to_value(summary)?;
                    entry["name"] = phase.name().into();
                    Ok(entry)
                })
                .collect::<Result<Vec<_>, serde_json::Error>>()
        };
        let phases = named(&mut self.phases.iter().map(TickStats::summary))
            .map_err(std::io::Error::other)?;
        let window = self
            .closed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .map(|(index, summaries)| {
                named(&mut summaries.into_iter())
                    .map(|phases| serde_json::json!({ "index": index, "phases": phases }))
            })
            .transpose()
            .map_err(std::io::Error::other)?;
        let json = serde_json::to_vec_pretty(&serde_json::json!({
            "phases": phases,
            "window_secs": WINDOW.as_secs(),
            "window": window,
        }))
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

/// Rewrites `path` every [`PERIOD`], closing a window every [`WINDOW`], until
/// the task is dropped. A write that fails is logged once, and the task keeps
/// trying. Each write runs on a blocking thread: a disk that stalls must not
/// hold up a runtime worker the fleet loop and its links share.
#[must_use = "dropping the handle leaves the task running; abort it to stop the writes"]
pub fn spawn(path: PathBuf, times: Arc<TickTimes>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(PERIOD);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let per_window = (WINDOW.as_secs() / PERIOD.as_secs()).max(1);
        let mut failed = false;
        // The first tick of an interval fires at once.
        ticker.tick().await;
        for round in 1_u64.. {
            ticker.tick().await;
            if round % per_window == 0 {
                times.close_window();
            }
            let (writer, to) = (Arc::clone(&times), path.clone());
            let written = tokio::task::spawn_blocking(move || writer.write(&to))
                .await
                .unwrap_or_else(|e| Err(std::io::Error::other(e)));
            match written {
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

    /// Stats are kept by `phase as usize` and written in the order of
    /// [`Phase::ALL`], so each phase must sit in `ALL` at its own index.
    #[test]
    fn every_phase_sits_in_the_list_at_its_own_index() {
        for (index, phase) in Phase::ALL.iter().enumerate() {
            assert_eq!(*phase as usize, index, "{}", phase.name());
        }
    }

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
        assert!(read["window"].is_null(), "no window has closed");
        assert!(!dir.join("ticks.json.next").exists(), "replaced whole");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A closed window holds only what it recorded, and the total keeps all.
    #[test]
    fn a_window_holds_only_its_own_ticks() {
        let times = TickTimes::new(Duration::from_millis(200));
        times.record(Phase::Core, Duration::from_millis(5));
        times.close_window();
        times.record(Phase::Core, Duration::from_millis(80));
        times.record(Phase::Core, Duration::from_millis(90));
        times.close_window();
        let dir = std::env::temp_dir().join(format!("fleet-tick-window-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ticks.json");

        times.write(&path).unwrap();
        let read: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let core = |phases: &serde_json::Value| {
            phases
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == "core")
                .unwrap()
                .clone()
        };
        assert_eq!(read["window_secs"], 60);
        assert_eq!(read["window"]["index"], 2);
        let window = core(&read["window"]["phases"]);
        assert_eq!(window["ticks"], 2);
        assert_eq!(window["exec"]["max_us"], 90_000);
        assert!(window["exec"]["p50_us"].as_u64().unwrap() >= 75_000);
        assert_eq!(core(&read["phases"])["ticks"], 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
