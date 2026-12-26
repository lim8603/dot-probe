//! The settings the fleet set on the robot, kept across its runs. See ADR-088.
//!
//! A robot started before it reaches its fleet runs by them all the same: how long to
//! look for the first pose is asked before any handover, and the values saved in the
//! console hold over the model file's with the fleet down too. The fleet hands them
//! over again on every connection, so a record lost costs the time until then.

use std::path::Path;

use probe_fleet_interface_conduit::pb;
use tokio::sync::watch;

use crate::kept_file::KeptFile;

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
    /// none, or they cannot be read or were another model's, which is logged: the robot
    /// then starts by its file.
    #[must_use]
    pub fn load(&self, model: &str) -> Option<KeptSettings> {
        let kept = self.file.load()?;
        if kept.model != model {
            tracing::warn!(
                "kept settings: they are of model `{}`, this robot is a `{model}`; starting \
                 by its file",
                kept.model
            );
            return None;
        }
        Some(kept)
    }
}

/// Keeps the record up to date: a task of its own writes each change handed to
/// [`keep`](Self::keep), and ends with the runtime.
#[derive(Debug)]
pub struct SettingsKeeper {
    kept: watch::Sender<Option<KeptSettings>>,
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
        tokio::spawn(
            file.file
                .write_newest(kept.subscribe(), failed, watch::Sender::new(None)),
        );
        Self { kept }
    }

    /// Hands the writer `record`, when it differs from the last one handed. `None`, a
    /// robot no fleet set anything on, leaves the file as it is.
    pub fn keep(&self, record: Option<KeptSettings>) {
        self.kept.send_if_modified(|held| {
            let changed = record.is_some() && *held != record;
            if changed {
                *held = record;
            }
            changed
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn record(model: &str, hash: &str) -> KeptSettings {
        KeptSettings {
            model: model.to_owned(),
            hash: hash.to_owned(),
            settings: Some(pb::RobotSettings::default()),
            drive: None,
        }
    }

    #[tokio::test]
    async fn the_newest_settings_are_kept_for_the_model_they_were_set_on() {
        let dir = std::env::temp_dir().join(format!("probe-kept-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = SettingsFile::in_dir(&dir);
        assert_eq!(file.load("amr"), None, "nothing kept yet");

        let keeper = SettingsKeeper::start(file.clone(), None, |_| {});
        keeper.keep(Some(record("amr", "one")));
        keeper.keep(Some(record("amr", "two")));
        keeper.keep(None);
        tokio::time::timeout(Duration::from_secs(10), async {
            while file.load("amr") != Some(record("amr", "two")) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("written in time");
        assert_eq!(file.load("forklift"), None, "another model's");

        std::fs::write(dir.join(FILE), [0xff; 7]).unwrap();
        assert_eq!(file.load("amr"), None, "a broken record is none");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
