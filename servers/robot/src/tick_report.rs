//! The real-time threads' tick timing, written to a file for whoever measures the
//! robot: `PROBE_TICK_REPORT=<path>` makes `robot-serve` rewrite it every
//! [`PERIOD`] and once more after its threads stop.
//!
//! The file is one JSON object, `{"threads": [{"name": …, "interval_us": …,
//! "ticks": …, "overruns": …, "wake": {…}, "exec": {…}, "response": {…}}]}`, each
//! spread in µs with its sample count, maximum and percentiles. A platform
//! certification reads it to judge the real-time threads' utilisation and worst
//! response against their budgets. See ADR-078.
//!
//! The file is replaced whole, through a file beside it, so a reader never sees
//! half of one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use probe_runtime::tick_stats::TickStats;

/// How often the file is rewritten while the robot runs.
pub const PERIOD: Duration = Duration::from_secs(1);

/// The environment variable naming the file.
pub const ENV: &str = "PROBE_TICK_REPORT";

/// The threads to report, by name.
pub type Threads = Vec<(String, Arc<TickStats>)>;

/// The file `PROBE_TICK_REPORT` names; `None` when it is unset or empty.
#[must_use]
pub fn path_from_env() -> Option<PathBuf> {
    std::env::var_os(ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Writes what `threads` have recorded to `path`.
///
/// # Errors
/// The file or the one beside it cannot be written or renamed.
pub fn write(path: &Path, threads: &[(String, Arc<TickStats>)]) -> std::io::Result<()> {
    let threads = threads
        .iter()
        .map(|(name, stats)| {
            let mut thread = serde_json::to_value(stats.summary())?;
            thread["name"] = name.as_str().into();
            Ok(thread)
        })
        .collect::<Result<Vec<_>, serde_json::Error>>()
        .map_err(std::io::Error::other)?;
    let json = serde_json::to_vec_pretty(&serde_json::json!({ "threads": threads }))
        .map_err(std::io::Error::other)?;
    let mut next = path.as_os_str().to_owned();
    next.push(".next");
    let next = PathBuf::from(next);
    std::fs::write(&next, json)?;
    std::fs::rename(&next, path)
}

/// Rewrites `path` every [`PERIOD`] until the task is dropped. A write that fails
/// is logged once, and the task keeps trying.
#[must_use = "dropping the handle leaves the task running; abort it to stop the writes"]
pub fn spawn(path: PathBuf, threads: Threads) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(PERIOD);
        let mut failed = false;
        loop {
            ticker.tick().await;
            match write(&path, &threads) {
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
    fn the_report_names_each_thread_with_its_spreads() {
        let stats = Arc::new(TickStats::new());
        stats.set_interval(Duration::from_millis(10));
        stats.ticked(Duration::from_micros(40), None, false);
        stats.woke(Duration::from_micros(12));
        stats.ticked(
            Duration::from_micros(60),
            Some(Duration::from_micros(75)),
            false,
        );
        let dir = std::env::temp_dir().join(format!("tick-report-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ticks.json");

        write(&path, &[("SafetyThread".to_owned(), stats)]).unwrap();
        let read: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let thread = &read["threads"][0];
        assert_eq!(thread["name"], "SafetyThread");
        assert_eq!(thread["interval_us"], 10_000);
        assert_eq!(thread["ticks"], 2);
        assert_eq!(thread["exec"]["max_us"], 60);
        assert_eq!(thread["response"]["samples"], 1);
        assert_eq!(thread["wake"]["max_us"], 12);
        assert!(!dir.join("ticks.json.next").exists(), "replaced whole");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
