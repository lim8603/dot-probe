//! The settings the fleet set on the robot, kept across its runs. See ADR-088.
//!
//! A robot started before it reaches its fleet runs by them all the same: how long to
//! look for the first pose is asked before any handover, and the values saved in the
//! console hold over the model file's with the fleet down too. The fleet hands them
//! over again on every connection, so a record lost costs the time until then.

use std::path::Path;
use std::time::Duration;

use probe_fleet_interface_conduit::pb;
use prost::Message as _;
use tokio::sync::watch;

use crate::kept_file::{KeptFile, Unreadable};

const FILE: &str = "settings.pb";

/// What is kept of them.
#[derive(Clone, PartialEq, prost::Message)]
pub struct KeptSettings {
    /// The robot model they were laid over, by its file's name: another model's
    /// settings are not this one's.
    #[prost(string, tag = "1")]
    pub model: String,
    /// The hash the fleet named them by.
    #[prost(string, tag = "2")]
    pub hash: String,
    /// As the fleet sent them, what the robot refused among them.
    #[prost(message, optional, tag = "3")]
    pub settings: Option<pb::RobotSettings>,
    /// The drive settings in force while the robot refuses the ones sent.
    #[prost(message, optional, tag = "4")]
    pub drive: Option<pb::DriveSettings>,
    /// How the robot docks while the values of the ones sent wait, and the deviation
    /// limits it goes by with it; `None` while none of them wait.
    #[prost(message, optional, tag = "5")]
    pub docks_by: Option<pb::RobotSettings>,
    /// Whether a payload is aboard or may be, which the robot sets down by how it docked
    /// as it took it in: what waits, or is set later, waits for that after a start too.
    #[prost(bool, tag = "6")]
    pub laden: bool,
}

/// The record in one data directory.
#[derive(Debug, Clone)]
pub struct SettingsFile {
    file: KeptFile<KeptSettings>,
}

impl SettingsFile {
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            file: KeptFile::in_dir(dir, FILE, "kept settings"),
        }
    }

    /// The settings an earlier run of a robot of `model` kept; `None` when there are
    /// none, or they were another model's, which is logged: the robot then starts by its
    /// file.
    ///
    /// # Errors
    /// They cannot be read; the robot starts by its file then too.
    pub fn load(&self, model: &str) -> Result<Option<KeptSettings>, Unreadable> {
        let Some(kept) = self.file.load()? else {
            return Ok(None);
        };
        if kept.model != model {
            tracing::warn!(
                "kept settings: they are of model `{}`, this robot is a `{model}`; starting \
                 by its file",
                kept.model
            );
            return Ok(None);
        }
        Ok(Some(kept))
    }

    /// Removes the settings an earlier run kept, as a start that begins a new world
    /// does. Nothing kept is nothing to remove.
    ///
    /// # Errors
    /// The file could not be removed, or its directory synced.
    pub async fn forget(&self) -> std::io::Result<()> {
        self.file.forget().await
    }
}

/// Whether two records write the same file. By value, settings that carry a number that
/// is none, which the robot refuses and keeps as sent, would never equal themselves.
fn same(a: Option<&KeptSettings>, b: Option<&KeptSettings>) -> bool {
    a.map(KeptSettings::encode_to_vec) == b.map(KeptSettings::encode_to_vec)
}

/// Keeps the record up to date: a task of its own writes each change handed to
/// [`keep`](Self::keep), and ends with the runtime, so a stop asked for waits on
/// [`flush`](Self::flush) first.
#[derive(Debug)]
pub struct SettingsKeeper {
    kept: watch::Sender<Option<KeptSettings>>,
    /// The record last on disk; `None` until a write succeeds.
    written: watch::Receiver<Option<KeptSettings>>,
}

impl SettingsKeeper {
    /// Starts writing `file`, which holds `kept` already. `failed` hears whether each
    /// write failed; a failed write is tried again until one succeeds. Call within a
    /// Tokio runtime.
    #[must_use]
    pub fn start(
        file: SettingsFile,
        kept: Option<KeptSettings>,
        failed: impl Fn(bool) + Send + 'static,
    ) -> Self {
        let kept = watch::Sender::new(kept);
        let (wrote, written) = watch::channel(None);
        tokio::spawn(file.file.write_newest(kept.subscribe(), failed, wrote));
        Self { kept, written }
    }

    /// Waits, at most `within`, until the newest record handed to [`keep`](Self::keep)
    /// is on disk. Returns whether it is.
    pub async fn flush(&self, within: Duration) -> bool {
        let newest = KeptFile::newest_written(&self.kept, self.written.clone(), same);
        tokio::time::timeout(within, newest).await.unwrap_or(false)
    }

    /// Hands the writer `record`, when it differs from the last one handed. `None`, a
    /// robot no fleet set anything on, leaves the file as it is.
    pub fn keep(&self, record: Option<KeptSettings>) {
        self.kept.send_if_modified(|held| {
            let changed = record.is_some() && !same(held.as_ref(), record.as_ref());
            if changed {
                *held = record;
            }
            changed
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(model: &str, hash: &str) -> KeptSettings {
        KeptSettings {
            model: model.to_owned(),
            hash: hash.to_owned(),
            settings: Some(pb::RobotSettings::default()),
            ..KeptSettings::default()
        }
    }

    /// Settings that come while a stop waits for the ones before are waited for as well.
    #[tokio::test]
    async fn a_stop_waits_for_settings_that_came_as_it_waited() {
        let dir = std::env::temp_dir().join(format!("probe-kept-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = SettingsFile::in_dir(&dir);
        let keeper = SettingsKeeper::start(file.clone(), None, |_| {});
        for (one, two) in [("a", "b"), ("c", "d")] {
            keeper.keep(Some(record("amr", one)));
            let (flushed, ()) = tokio::join!(keeper.flush(Duration::from_secs(2)), async {
                keeper.keep(Some(record("amr", two)));
            });
            assert!(flushed, "{two}");
            assert_eq!(file.load("amr"), Ok(Some(record("amr", two))));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn the_newest_settings_are_kept_for_the_model_they_were_set_on() {
        let dir = std::env::temp_dir().join(format!("probe-kept-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = SettingsFile::in_dir(&dir);
        assert_eq!(file.load("amr"), Ok(None), "nothing kept yet");

        let keeper = SettingsKeeper::start(file.clone(), None, |_| {});
        keeper.keep(Some(record("amr", "one")));
        keeper.keep(Some(record("amr", "two")));
        keeper.keep(None);
        assert!(keeper.flush(Duration::from_secs(10)).await);
        assert_eq!(file.load("amr"), Ok(Some(record("amr", "two"))));
        assert_eq!(file.load("forklift"), Ok(None), "another model's");

        std::fs::write(dir.join(FILE), [0xff; 7]).unwrap();
        assert_eq!(file.load("amr"), Err(Unreadable), "a broken record is none");
        file.forget().await.unwrap();
        assert!(!dir.join(FILE).exists(), "forgotten");

        // A number that is none equals nothing, itself included.
        let odd = || {
            let mut odd = record("amr", "odd");
            odd.settings = Some(pb::RobotSettings {
                docking: Some(pb::DockTolerance {
                    position_m: f64::NAN,
                    ..pb::DockTolerance::default()
                }),
                ..pb::RobotSettings::default()
            });
            odd
        };
        keeper.keep(Some(odd()));
        assert!(keeper.flush(Duration::from_secs(10)).await);
        let mut handed = keeper.kept.subscribe();
        handed.mark_unchanged();
        keeper.keep(Some(odd()));
        assert!(
            !handed.has_changed().unwrap(),
            "the same is not written again"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
