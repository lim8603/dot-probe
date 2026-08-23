//! Runtime-mutable retention config for the fleet's two recording axes
//! (ADR-056 S4, TASK-172, Master #170).
//!
//! The ops-history index (daily counts/list, 30-day default) and the mcap rewind
//! recording (replay scrub, 24-hour default) are **two separate retention axes**
//! (S3, see [`crate::timeline_index`]): different purpose, different span. Until
//! now both were startup-only env knobs (`OPS_HISTORY_RETENTION_DAYS`,
//! `REWIND_RETENTION_HOURS`). S4 lets an administrator adjust them from the
//! console settings page, applied **without a restart** (Master #170: fleet-owned,
//! persisted, runtime-effective).
//!
//! Ownership: the fleet owns this — it records, indexes, and serves the queries,
//! and the console already reads `/timeline/*` from the fleet directly, so the
//! settings ride the same channel (no Solution DB / `SyncFleet` detour).
//!
//! Persistence: a fleet-local `retention_config.json` beside the recording dir
//! (co-located with the recording lifecycle, ADR-056 D5). The **file is the SSOT
//! once written**; env is only the initial default for a fresh deployment that
//! has never saved (mirrors TASK-158 R3 "DB=SSOT, env/file = fallback only" —
//! here the fleet-local file plays the store since this axis is fleet-owned).
//!
//! Runtime effect: each retention value is an [`AtomicU64`] of **milliseconds**
//! shared with the recorder / index writer threads, which read it every prune
//! cycle (they no longer capture a constant). A [`set`](RetentionConfig::set)
//! stores the new ms and rewrites the file; the next prune uses it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// Milliseconds in a day / hour — the persisted user units (days, hours) convert
/// to the ms the prune threads work in.
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const HOUR_MS: u64 = 60 * 60 * 1000;

/// The file name under the recording directory holding the saved settings.
const FILE_NAME: &str = "retention_config.json";

/// The on-disk shape — the two knobs in the units the settings page speaks
/// (ops in days, rewind in hours). `#[serde(default)]` so a file written by an
/// older build (or a hand-edit missing a field) falls back rather than failing.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct PersistedRetention {
    ops_history_retention_days: u64,
    rewind_retention_hours: u64,
}

/// A validation or persistence failure from [`RetentionConfig::set`].
#[derive(Debug)]
pub enum RetentionError {
    /// A value was below the floor (both must be at least 1 of their unit).
    Invalid(String),
    /// The config file could not be written.
    Io(std::io::Error),
}

impl std::fmt::Display for RetentionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(m) => write!(f, "invalid retention: {m}"),
            Self::Io(e) => write!(f, "retention config write failed: {e}"),
        }
    }
}

impl std::error::Error for RetentionError {}

/// The live, persisted retention settings for both recording axes. Cloneable via
/// `Arc`; the ms atomics are shared with the prune threads.
#[derive(Debug)]
pub struct RetentionConfig {
    /// Where the settings persist (`<recording dir>/retention_config.json`).
    path: PathBuf,
    /// Ops-history retention in ms — shared with the index writer thread.
    ops_ms: Arc<AtomicU64>,
    /// Rewind recording retention in ms — shared with the recorder thread.
    rewind_ms: Arc<AtomicU64>,
}

impl RetentionConfig {
    /// Load the saved settings from `dir`, or seed them from the env-derived
    /// defaults (`env_days`, `env_hours`) and write the file so it exists. The
    /// file wins over env once present (it is the SSOT after the first save).
    ///
    /// Values below 1 (however they arrive) are clamped up to 1 — a zero window
    /// would prune everything every cycle.
    #[must_use]
    pub fn load_or_init(dir: &Path, env_days: u64, env_hours: u64) -> Arc<Self> {
        // Own the directory: this runs before the recorder creates it, so a
        // fresh deployment's first seed would otherwise fail (dir absent) and
        // the file would not appear until the first save.
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join(FILE_NAME);
        let (days, hours) = match std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedRetention>(&s).ok())
        {
            Some(p) => (p.ops_history_retention_days, p.rewind_retention_hours),
            None => (env_days, env_hours),
        };
        let days = days.max(1);
        let hours = hours.max(1);
        let cfg = Arc::new(Self {
            path,
            ops_ms: Arc::new(AtomicU64::new(days.saturating_mul(DAY_MS))),
            rewind_ms: Arc::new(AtomicU64::new(hours.saturating_mul(HOUR_MS))),
        });
        // Seed the file if it was absent/unreadable, so a later read is a hit and
        // the saved settings are visible on disk. A write failure here is only a
        // warning — the in-memory config still governs this run.
        if let Err(e) = cfg.persist() {
            tracing::warn!("retention config could not be seeded at startup: {e}");
        }
        cfg
    }

    /// Current ops-history retention in **days** (what the settings page shows).
    #[must_use]
    pub fn ops_history_days(&self) -> u64 {
        self.ops_ms.load(Ordering::Relaxed) / DAY_MS
    }

    /// Current rewind-recording retention in **hours**.
    #[must_use]
    pub fn rewind_hours(&self) -> u64 {
        self.rewind_ms.load(Ordering::Relaxed) / HOUR_MS
    }

    /// The ms atomic the index writer thread reads each prune (ADR-056 S3).
    #[must_use]
    pub fn ops_ms_handle(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.ops_ms)
    }

    /// The ms atomic the recorder thread reads each retention sweep.
    #[must_use]
    pub fn rewind_ms_handle(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.rewind_ms)
    }

    /// Apply new settings: validate (both ≥ 1), update the shared ms atomics so
    /// the next prune uses them, and rewrite the file so the change survives a
    /// restart. On a write failure the atomics are left updated (this run honors
    /// the change) but the error is returned so the caller can report it.
    ///
    /// # Errors
    /// [`RetentionError::Invalid`] if either value is 0; [`RetentionError::Io`]
    /// if the file could not be written.
    pub fn set(&self, days: u64, hours: u64) -> Result<(), RetentionError> {
        if days < 1 {
            return Err(RetentionError::Invalid(
                "ops-history retention must be at least 1 day".into(),
            ));
        }
        if hours < 1 {
            return Err(RetentionError::Invalid(
                "rewind retention must be at least 1 hour".into(),
            ));
        }
        self.ops_ms
            .store(days.saturating_mul(DAY_MS), Ordering::Relaxed);
        self.rewind_ms
            .store(hours.saturating_mul(HOUR_MS), Ordering::Relaxed);
        self.persist()
    }

    /// Write the current settings to the file atomically (temp + rename) so a
    /// crash mid-write never leaves a half-written config the next start reads.
    fn persist(&self) -> Result<(), RetentionError> {
        let body = PersistedRetention {
            ops_history_retention_days: self.ops_history_days(),
            rewind_retention_hours: self.rewind_hours(),
        };
        let json = serde_json::to_string_pretty(&body)
            .map_err(|e| RetentionError::Io(std::io::Error::other(e)))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(RetentionError::Io)?;
        std::fs::rename(&tmp, &self.path).map_err(RetentionError::Io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("probe-retention-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn seeds_from_env_when_no_file_and_writes_it() {
        let dir = scratch("seed");
        let cfg = RetentionConfig::load_or_init(&dir, 30, 24);
        assert_eq!(cfg.ops_history_days(), 30);
        assert_eq!(cfg.rewind_hours(), 24);
        // The file now exists and a re-load reads it back (a hit).
        assert!(dir.join(FILE_NAME).exists());
        let again = RetentionConfig::load_or_init(&dir, 999, 999);
        assert_eq!(
            again.ops_history_days(),
            30,
            "file wins over env once written"
        );
        assert_eq!(again.rewind_hours(), 24);
    }

    #[test]
    fn set_updates_atomics_and_persists() {
        let dir = scratch("set");
        let cfg = RetentionConfig::load_or_init(&dir, 30, 24);
        let ops_ms = cfg.ops_ms_handle();
        cfg.set(7, 12).unwrap();
        assert_eq!(cfg.ops_history_days(), 7);
        assert_eq!(cfg.rewind_hours(), 12);
        // The shared atomic the writer thread reads sees the new value.
        assert_eq!(ops_ms.load(Ordering::Relaxed), 7 * DAY_MS);
        // A fresh load reads the persisted change.
        let reloaded = RetentionConfig::load_or_init(&dir, 30, 24);
        assert_eq!(reloaded.ops_history_days(), 7);
        assert_eq!(reloaded.rewind_hours(), 12);
    }

    #[test]
    fn set_rejects_zero() {
        let dir = scratch("zero");
        let cfg = RetentionConfig::load_or_init(&dir, 30, 24);
        assert!(matches!(cfg.set(0, 24), Err(RetentionError::Invalid(_))));
        assert!(matches!(cfg.set(30, 0), Err(RetentionError::Invalid(_))));
        // A rejected set leaves the prior values intact.
        assert_eq!(cfg.ops_history_days(), 30);
        assert_eq!(cfg.rewind_hours(), 24);
    }

    #[test]
    fn clamps_sub_one_values_on_load() {
        let dir = scratch("clamp");
        let cfg = RetentionConfig::load_or_init(&dir, 0, 0);
        assert_eq!(cfg.ops_history_days(), 1, "a zero window is clamped to 1");
        assert_eq!(cfg.rewind_hours(), 1);
    }
}
