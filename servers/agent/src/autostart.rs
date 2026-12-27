//! Starting managed programs without being told to: once after each host boot, and after the
//! agent's own restart only where that is asked for.
//!
//! The agent acts only on what its ledger records ([`AutostartOptions`] on each
//! [`ManagedEntry`]); nothing recorded starts nothing. Solution owns the values and sends them
//! with `Configure`; the ledger keeps them, so the sequence runs while Solution is out of reach.
//!
//! Programs start in ascending [`AutostartOptions::start_order`]. Programs with the same number
//! start together, each after its own delay, and the next number's turn comes once every one of
//! them is ready: it answers `Alive` with `ready`, or was started when it has no lower axis to
//! ask. One that is not ready within [`READY_BOUND`] is logged and passed over, so one stuck
//! program never keeps the rest (the drive server above all) down.
//!
//! When its turn comes each program is checked again: one whose options no longer ask for it
//! (a `Configure` arrived during its delay) is passed over, and one that already runs — this
//! agent run already handled it, it answers on its lower axis, or the OS process list still shows
//! its recorded pid under its executable's name — is not started again. The next number still
//! waits for a program that already runs to be ready, as it would for one this agent started: a
//! program a person or an earlier agent run started may still be coming up. See ADR-048.
//!
//! One whose options say [`AutostartOptions::ask_first`] is not started here at all: when its turn
//! comes the agent only reports that it waits, and Solution starts it. The next number waits for it
//! as for any other, within the same bound. The wait outlives the agent ([`LeftToSolution`]): its
//! boot will not come again, and nothing else would start the program or say why it is down.

use std::time::Duration;

use probe_system::boot::BootCheck;
use serde::{Deserialize, Serialize};

use crate::supervise::ManagedEntry;

/// How long the next start-order waits for the programs of the one before to be ready.
pub const READY_BOUND: Duration = Duration::from_mins(1);

/// How often readiness is asked while waiting.
pub const READY_POLL: Duration = Duration::from_millis(500);

/// The start options of one managed program, as Solution sent them. The default is all off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutostartOptions {
    /// Start once after each host boot.
    pub enabled: bool,
    /// Seconds to wait, once the program's turn has come, before starting it.
    pub start_delay_secs: u32,
    /// Ascending; the same number starts together.
    pub start_order: u32,
    /// After the agent restarts within one boot, start the program when it is not running.
    pub after_agent_restart: bool,
    /// Leave the start to Solution when the turn comes. For a program that must not run beside
    /// one on another host, which this host cannot see: what is recorded here may be from before
    /// it went down. See ADR-081.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ask_first: bool,
}

impl AutostartOptions {
    /// True for the default, which the ledger file leaves out.
    #[must_use]
    pub fn is_off(&self) -> bool {
        *self == Self::default()
    }
}

/// Why the agent is starting: the host booted, or only the agent restarted.
///
/// A boot that cannot be told (an unreadable per-boot value) counts as an agent restart, the
/// side that never revives a program a person stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occasion {
    /// The first agent start since the host booted.
    HostBoot,
    /// The agent restarted within one boot, or the boot could not be told.
    AgentRestart,
}

impl From<&BootCheck> for Occasion {
    fn from(check: &BootCheck) -> Self {
        match check {
            BootCheck::NewBoot => Self::HostBoot,
            BootCheck::SameBoot | BootCheck::Unknown(_) => Self::AgentRestart,
        }
    }
}

/// The programs of this boot whose start is left to Solution and that nobody has started or
/// stopped yet, kept in a file of the agent's data directory.
#[cfg(feature = "serve")]
#[derive(Debug)]
pub(crate) struct LeftToSolution {
    path: std::path::PathBuf,
    programs: std::sync::Mutex<std::collections::BTreeSet<String>>,
}

#[cfg(feature = "serve")]
impl LeftToSolution {
    /// Reads what an earlier run of the agent left; a file that cannot be read leaves nothing.
    pub(crate) fn load(data_dir: &std::path::Path) -> Self {
        let path = data_dir.join("left-to-solution.json");
        let programs = match std::fs::read(&path) {
            Ok(body) => serde_json::from_slice(&body).unwrap_or_else(|e| {
                tracing::warn!(path = %path.display(), error = %e, "agent: which programs wait to be started is not known");
                std::collections::BTreeSet::new()
            }),
            Err(_) => std::collections::BTreeSet::new(),
        };
        Self {
            path,
            programs: std::sync::Mutex::new(programs),
        }
    }

    pub(crate) fn programs(&self) -> std::collections::BTreeSet<String> {
        self.programs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// `package` was started or stopped, or is not to be started: it is left no longer.
    pub(crate) fn settle(&self, package: &str) {
        self.change(|left| {
            left.remove(package);
        });
    }

    /// Changes them, and the file with them when that made a difference.
    pub(crate) fn change(&self, change: impl FnOnce(&mut std::collections::BTreeSet<String>)) {
        let mut programs = self
            .programs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = programs.clone();
        change(&mut programs);
        if *programs == before {
            return;
        }
        let written = serde_json::to_vec(&*programs)
            .map_err(std::io::Error::other)
            .and_then(|body| crate::files::write_atomic(&self.path, &body));
        if let Err(e) = written {
            tracing::warn!(path = %self.path.display(), error = %e, "agent: which programs wait to be started is not kept for its next run");
        }
    }
}

/// Whether `options` ask for a start on this occasion.
#[must_use]
pub fn wants(options: &AutostartOptions, occasion: Occasion) -> bool {
    options.enabled && (occasion == Occasion::HostBoot || options.after_agent_restart)
}

/// One program's place in the sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Which package.
    pub package_name: String,
    /// Waited once its group's turn has come.
    pub delay: Duration,
}

/// The programs to start on this occasion, in groups of one start order each, ascending.
///
/// Within a group the order is by package name, so the log reads the same every time.
#[must_use]
pub fn plan<'a>(
    entries: impl IntoIterator<Item = &'a ManagedEntry>,
    occasion: Occasion,
) -> Vec<Vec<Step>> {
    let mut chosen: Vec<&ManagedEntry> = entries
        .into_iter()
        .filter(|e| wants(&e.autostart, occasion))
        .collect();
    chosen.sort_by(|a, b| {
        (a.autostart.start_order, &a.package_name).cmp(&(b.autostart.start_order, &b.package_name))
    });
    let mut groups: Vec<Vec<Step>> = Vec::new();
    let mut current: Option<u32> = None;
    for entry in chosen {
        let step = Step {
            package_name: entry.package_name.clone(),
            delay: Duration::from_secs(u64::from(entry.autostart.start_delay_secs)),
        };
        if current == Some(entry.autostart.start_order) {
            if let Some(group) = groups.last_mut() {
                group.push(step);
            }
        } else {
            current = Some(entry.autostart.start_order);
            groups.push(vec![step]);
        }
    }
    groups
}

/// The name the agent's boot check is recorded under: one per data directory, so two agents
/// on one host (a drill, a pair) each answer for themselves.
#[must_use]
pub fn boot_marker_name(data_dir: &std::path::Path) -> String {
    let path = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    // FNV-1a: stable across runs and platforms, which the std hasher does not promise.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("agent-{hash:016x}")
}

/// What a program is, asked just before its turn and while waiting for it.
#[cfg(feature = "serve")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    /// Answers `Alive` with `ready`.
    Ready,
    /// Started, not ready yet.
    NotYet,
    /// Started, and nothing to ask: no lower axis.
    NoLowerAxis,
    /// Died before it was ready.
    Exited,
}

/// How one program's turn ended.
#[cfg(feature = "serve")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Left alone; the reason.
    Skipped(String),
    /// Started and ready, or started with no lower axis.
    Started,
    /// Started, not ready within the bound.
    NotReady,
    /// Left to Solution to start.
    AwaitsWord,
    /// Did not start, or died before it was ready; the reason.
    Failed(String),
}

/// The hands the sequence works through, so a test can stand in for the agent.
#[cfg(feature = "serve")]
pub trait Launcher {
    /// Whether the program's current options still ask for a start on `occasion`.
    fn wanted(&self, package_name: &str, occasion: Occasion) -> bool;
    /// Whether Solution is to start the program rather than this agent.
    fn asks_first(&self, package_name: &str) -> bool;
    /// Reports from now on that the program's turn came on `occasion` and it waits to be started.
    fn await_word(&self, package_name: &str, occasion: Occasion);
    /// Why the program must not be started again, or `None` to start it.
    fn already_running(
        &self,
        package_name: &str,
    ) -> impl std::future::Future<Output = Option<String>> + Send;
    /// Starts it.
    fn start(
        &self,
        package_name: &str,
    ) -> impl std::future::Future<Output = Result<(), String>> + Send;
    /// The program's turn is over: it was started, failed to, or is left alone.
    fn turn_over(&self, _package_name: &str) {}
    /// Whether it is ready.
    fn readiness(&self, package_name: &str) -> impl std::future::Future<Output = Readiness> + Send;
}

/// Runs the sequence and returns each program's outcome, in the order of `groups`.
#[cfg(feature = "serve")]
pub async fn run<L: Launcher + Sync>(
    launcher: &L,
    occasion: Occasion,
    groups: Vec<Vec<Step>>,
    bound: Duration,
) -> Vec<(String, Outcome)> {
    let mut outcomes = Vec::new();
    for group in groups {
        let turns = group.into_iter().map(|step| async move {
            tokio::time::sleep(step.delay).await;
            let outcome = turn(launcher, occasion, &step.package_name, bound).await;
            match &outcome {
                Outcome::Started => {
                    tracing::info!(package = %step.package_name, "agent: started on its own");
                }
                Outcome::Skipped(why) => {
                    tracing::info!(package = %step.package_name, %why, "agent: not started on its own");
                }
                Outcome::NotReady => tracing::warn!(
                    package = %step.package_name,
                    bound_secs = bound.as_secs(),
                    "agent: started on its own but not ready in time — the next start order goes on"
                ),
                Outcome::AwaitsWord => tracing::info!(
                    package = %step.package_name,
                    "agent: left to Solution to start"
                ),
                Outcome::Failed(why) => {
                    tracing::warn!(package = %step.package_name, %why, "agent: could not start on its own");
                }
            }
            (step.package_name, outcome)
        });
        outcomes.extend(futures_util::future::join_all(turns).await);
    }
    outcomes
}

#[cfg(feature = "serve")]
async fn turn<L: Launcher + Sync>(
    launcher: &L,
    occasion: Occasion,
    package_name: &str,
    bound: Duration,
) -> Outcome {
    if !launcher.wanted(package_name, occasion) {
        launcher.turn_over(package_name);
        return Outcome::Skipped("its start options no longer ask for it".to_owned());
    }
    if let Some(why) = launcher.already_running(package_name).await {
        launcher.turn_over(package_name);
        if wait_ready(launcher, package_name, bound).await == Waited::TimedOut {
            tracing::warn!(
                %package_name,
                bound_secs = bound.as_secs(),
                "agent: already running but not ready in time — the next start order goes on"
            );
        }
        return Outcome::Skipped(why);
    }
    if launcher.asks_first(package_name) {
        launcher.await_word(package_name, occasion);
        launcher.turn_over(package_name);
        wait_ready(launcher, package_name, bound).await;
        return Outcome::AwaitsWord;
    }
    let started = launcher.start(package_name).await;
    launcher.turn_over(package_name);
    if let Err(e) = started {
        return Outcome::Failed(e);
    }
    match wait_ready(launcher, package_name, bound).await {
        Waited::Ready => Outcome::Started,
        Waited::Exited => Outcome::Failed("exited before it was ready".to_owned()),
        Waited::TimedOut => Outcome::NotReady,
    }
}

#[cfg(feature = "serve")]
#[derive(Debug, PartialEq, Eq)]
enum Waited {
    /// Ready, or nothing to ask.
    Ready,
    /// Not running: it died, or a person stopped it.
    Exited,
    /// Still not ready at the bound.
    TimedOut,
}

/// Asks the program's readiness until it is ready, gone, or `bound` has passed.
#[cfg(feature = "serve")]
async fn wait_ready<L: Launcher + Sync>(
    launcher: &L,
    package_name: &str,
    bound: Duration,
) -> Waited {
    let deadline = tokio::time::Instant::now() + bound;
    loop {
        match launcher.readiness(package_name).await {
            Readiness::Ready | Readiness::NoLowerAxis => return Waited::Ready,
            Readiness::Exited => return Waited::Exited,
            Readiness::NotYet => {}
        }
        if tokio::time::Instant::now() >= deadline {
            return Waited::TimedOut;
        }
        tokio::time::sleep(READY_POLL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, autostart: AutostartOptions) -> ManagedEntry {
        ManagedEntry {
            autostart,
            ..ManagedEntry::new(name, "1.0.0", "x")
        }
    }

    fn on(order: u32, delay: u32, after_agent_restart: bool) -> AutostartOptions {
        AutostartOptions {
            enabled: true,
            start_delay_secs: delay,
            start_order: order,
            after_agent_restart,
            ask_first: false,
        }
    }

    fn names(groups: &[Vec<Step>]) -> Vec<Vec<&str>> {
        groups
            .iter()
            .map(|g| g.iter().map(|s| s.package_name.as_str()).collect())
            .collect()
    }

    #[test]
    fn nothing_recorded_starts_nothing() {
        let entries = [entry("a", AutostartOptions::default())];
        assert!(plan(&entries, Occasion::HostBoot).is_empty());
    }

    #[test]
    fn a_boot_starts_every_enabled_program_in_ascending_order_the_same_number_together() {
        let entries = [
            entry("fleet", on(20, 0, false)),
            entry("db", on(10, 5, false)),
            entry("tools", AutostartOptions::default()),
            entry("cache", on(10, 0, false)),
            entry("ui", on(30, 2, true)),
        ];
        let groups = plan(&entries, Occasion::HostBoot);
        assert_eq!(
            names(&groups),
            vec![vec!["cache", "db"], vec!["fleet"], vec!["ui"]]
        );
        assert_eq!(groups[0][1].delay, Duration::from_secs(5));
    }

    #[test]
    fn an_agent_restart_starts_only_what_asks_for_it() {
        let entries = [
            entry("drive", on(10, 0, true)),
            entry("tools", on(20, 0, false)),
        ];
        assert_eq!(
            names(&plan(&entries, Occasion::AgentRestart)),
            vec![vec!["drive"]]
        );
    }

    #[test]
    fn a_boot_that_cannot_be_told_counts_as_an_agent_restart() {
        assert_eq!(Occasion::from(&BootCheck::NewBoot), Occasion::HostBoot);
        assert_eq!(Occasion::from(&BootCheck::SameBoot), Occasion::AgentRestart);
        assert_eq!(
            Occasion::from(&BootCheck::Unknown("x".to_owned())),
            Occasion::AgentRestart
        );
    }

    #[test]
    fn the_options_left_off_are_left_out_of_the_ledger_and_read_back_as_off() {
        let off = serde_json::to_value(entry("a", AutostartOptions::default())).expect("json");
        assert!(off.get("autostart").is_none(), "{off}");
        let legacy: ManagedEntry = serde_json::from_value(serde_json::json!({
            "package_name": "a", "version": "1", "executable": "x"
        }))
        .expect("an entry written before the options");
        assert!(legacy.autostart.is_off());
        let set = serde_json::to_value(entry("a", on(10, 5, true))).expect("json");
        let back: ManagedEntry = serde_json::from_value(set).expect("round trip");
        assert_eq!(back.autostart, on(10, 5, true));
    }

    #[test]
    fn each_data_directory_gets_its_own_boot_marker() {
        let a = boot_marker_name(std::path::Path::new("/var/lib/probe/agent"));
        let b = boot_marker_name(std::path::Path::new("/var/lib/probe/agent-b"));
        assert_ne!(a, b);
        assert_eq!(
            a,
            boot_marker_name(std::path::Path::new("/var/lib/probe/agent"))
        );
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }

    #[cfg(feature = "serve")]
    mod sequence {
        use super::super::*;
        use std::collections::BTreeMap;
        use std::sync::Mutex;

        /// Records when each program was asked to start, and answers readiness from a script.
        #[derive(Default)]
        struct Fake {
            running: BTreeMap<String, String>,
            unwanted: Mutex<Vec<String>>,
            refuse: Vec<String>,
            ask_first: Vec<String>,
            awaiting: Mutex<Vec<(String, Occasion)>>,
            ready_after: BTreeMap<String, Duration>,
            no_lower_axis: Vec<String>,
            started: Mutex<Vec<(String, Duration)>>,
            epoch: Option<tokio::time::Instant>,
        }

        impl Fake {
            fn since(&self) -> Duration {
                self.epoch.map_or(Duration::ZERO, |e| e.elapsed())
            }
            fn started_at(&self, name: &str) -> Option<Duration> {
                self.started
                    .lock()
                    .expect("lock")
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, at)| *at)
            }
        }

        impl Launcher for Fake {
            fn wanted(&self, package_name: &str, _: Occasion) -> bool {
                !self
                    .unwanted
                    .lock()
                    .expect("lock")
                    .iter()
                    .any(|n| n == package_name)
            }
            fn asks_first(&self, package_name: &str) -> bool {
                self.ask_first.iter().any(|n| n == package_name)
            }
            fn await_word(&self, package_name: &str, occasion: Occasion) {
                self.awaiting
                    .lock()
                    .expect("lock")
                    .push((package_name.to_owned(), occasion));
            }
            async fn already_running(&self, package_name: &str) -> Option<String> {
                self.running.get(package_name).cloned()
            }
            async fn start(&self, package_name: &str) -> Result<(), String> {
                if self.refuse.iter().any(|r| r == package_name) {
                    return Err("spawn failed".to_owned());
                }
                self.started
                    .lock()
                    .expect("lock")
                    .push((package_name.to_owned(), self.since()));
                Ok(())
            }
            async fn readiness(&self, package_name: &str) -> Readiness {
                if self.no_lower_axis.iter().any(|n| n == package_name) {
                    return Readiness::NoLowerAxis;
                }
                let Some(started) = self.started_at(package_name) else {
                    return Readiness::NotYet;
                };
                match self.ready_after.get(package_name) {
                    Some(after) if self.since() >= started + *after => Readiness::Ready,
                    Some(_) => Readiness::NotYet,
                    None => Readiness::Ready,
                }
            }
        }

        fn step(name: &str, delay: u64) -> Step {
            Step {
                package_name: name.to_owned(),
                delay: Duration::from_secs(delay),
            }
        }

        #[tokio::test(start_paused = true)]
        async fn the_next_order_waits_for_the_one_before_to_be_ready_and_each_its_own_delay() {
            let fake = Fake {
                ready_after: [("db".to_owned(), Duration::from_secs(4))].into(),
                epoch: Some(tokio::time::Instant::now()),
                ..Fake::default()
            };
            let groups = vec![
                vec![step("db", 2), step("cache", 0)],
                vec![step("fleet", 1)],
            ];
            let outcomes = run(&fake, Occasion::HostBoot, groups, READY_BOUND).await;
            assert!(
                outcomes.iter().all(|(_, o)| *o == Outcome::Started),
                "{outcomes:?}"
            );
            assert_eq!(fake.started_at("cache"), Some(Duration::ZERO));
            assert_eq!(fake.started_at("db"), Some(Duration::from_secs(2)));
            // db ready at 2 + 4, polled every half second; fleet waits its own second after that.
            let fleet = fake.started_at("fleet").expect("fleet started");
            assert!(fleet >= Duration::from_secs(7), "{fleet:?}");
            assert!(fleet < Duration::from_secs(8), "{fleet:?}");
        }

        #[tokio::test(start_paused = true)]
        async fn a_program_that_never_gets_ready_holds_the_next_order_only_until_the_bound() {
            let fake = Fake {
                ready_after: [("stuck".to_owned(), Duration::from_hours(1))].into(),
                epoch: Some(tokio::time::Instant::now()),
                ..Fake::default()
            };
            let groups = vec![vec![step("stuck", 0)], vec![step("drive", 0)]];
            let outcomes = run(&fake, Occasion::HostBoot, groups, Duration::from_mins(1)).await;
            assert_eq!(outcomes[0].1, Outcome::NotReady);
            assert_eq!(outcomes[1].1, Outcome::Started);
            let drive = fake.started_at("drive").expect("drive started");
            assert!(
                drive >= Duration::from_mins(1) && drive < Duration::from_secs(61),
                "{drive:?}"
            );
        }

        #[tokio::test(start_paused = true)]
        async fn what_already_runs_is_left_alone_and_a_failed_start_does_not_stop_the_rest() {
            let fake = Fake {
                running: [("drive".to_owned(), "pid 42 runs".to_owned())].into(),
                refuse: vec!["broken".to_owned()],
                no_lower_axis: vec!["tools".to_owned()],
                epoch: Some(tokio::time::Instant::now()),
                ..Fake::default()
            };
            let groups = vec![
                vec![step("drive", 0), step("broken", 0)],
                vec![step("tools", 0)],
            ];
            let outcomes: BTreeMap<_, _> = run(&fake, Occasion::HostBoot, groups, READY_BOUND)
                .await
                .into_iter()
                .collect();
            assert_eq!(
                outcomes["drive"],
                Outcome::Skipped("pid 42 runs".to_owned())
            );
            assert!(matches!(outcomes["broken"], Outcome::Failed(_)));
            assert_eq!(outcomes["tools"], Outcome::Started);
            assert_eq!(fake.started_at("drive"), None);
        }

        #[tokio::test(start_paused = true)]
        async fn one_that_asks_first_is_left_to_solution_and_holds_the_next_order_until_the_bound()
        {
            let fake = Fake {
                ask_first: vec!["fleet".to_owned()],
                epoch: Some(tokio::time::Instant::now()),
                ..Fake::default()
            };
            let groups = vec![vec![step("fleet", 0)], vec![step("tools", 0)]];
            let outcomes = run(&fake, Occasion::HostBoot, groups, Duration::from_mins(1)).await;
            assert_eq!(fake.started_at("fleet"), None);
            assert_eq!(outcomes[0].1, Outcome::AwaitsWord);
            assert_eq!(
                *fake.awaiting.lock().expect("lock"),
                [("fleet".to_owned(), Occasion::HostBoot)]
            );
            let tools = fake.started_at("tools").expect("tools started");
            assert!(tools >= Duration::from_mins(1), "{tools:?}");
        }

        #[tokio::test(start_paused = true)]
        async fn an_already_running_program_still_holds_the_next_order_until_ready() {
            let fake = Fake {
                running: [("db".to_owned(), "already runs".to_owned())].into(),
                ready_after: [("db".to_owned(), Duration::from_secs(4))].into(),
                started: Mutex::new(vec![("db".to_owned(), Duration::ZERO)]),
                epoch: Some(tokio::time::Instant::now()),
                ..Fake::default()
            };
            let groups = vec![vec![step("db", 0)], vec![step("fleet", 0)]];
            let outcomes = run(&fake, Occasion::HostBoot, groups, READY_BOUND).await;
            assert_eq!(outcomes[0].1, Outcome::Skipped("already runs".to_owned()));
            let fleet = fake.started_at("fleet").expect("fleet started");
            assert!(fleet >= Duration::from_secs(4), "{fleet:?}");
            let db_starts = fake
                .started
                .lock()
                .expect("lock")
                .iter()
                .filter(|(n, _)| n == "db")
                .count();
            assert_eq!(db_starts, 1, "db is not started again");
        }

        #[tokio::test(start_paused = true)]
        async fn a_program_switched_off_during_its_delay_is_not_started() {
            let fake = Fake {
                epoch: Some(tokio::time::Instant::now()),
                ..Fake::default()
            };
            let groups = vec![vec![step("drive", 30), step("tools", 30)]];
            let (outcomes, ()) =
                tokio::join!(run(&fake, Occasion::HostBoot, groups, READY_BOUND), async {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    fake.unwanted.lock().expect("lock").push("drive".to_owned());
                });
            let outcomes: BTreeMap<_, _> = outcomes.into_iter().collect();
            assert!(
                matches!(outcomes["drive"], Outcome::Skipped(_)),
                "{outcomes:?}"
            );
            assert_eq!(fake.started_at("drive"), None);
            assert_eq!(fake.started_at("tools"), Some(Duration::from_secs(30)));
        }
    }
}
