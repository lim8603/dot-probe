//! The work the robot last reported that must outlive the program: the mission it
//! is on, the tasks of it it finished and the last task it ended without
//! completing it.
//!
//! The fleet learns that a task is done from the state frames that list it, and
//! why one ended from the frames that carry its ending. Held only in memory, both
//! would go with a stop, a reset or a power cut that came before a frame took them
//! out, and the fleet would read work the robot finished as work it came back
//! without. Kept here, the next start reports them again from its first frame. The
//! task the robot was on is not kept: its route went with the runtime, and the
//! robot does not take it up again. See ADR-051.
//!
//! The record is the state frame's own message with only those fields set, so it
//! reads back as the wire carries them. One writer writes it, the newest record
//! each time.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use probe_fleet_interface_conduit::pb;
use tokio::sync::watch;

use crate::fleet_link::Link;
use crate::kept_file::{KeptFile, Unreadable};

const FILE: &str = "frontier.pb";

/// Takes back into `link` what an earlier run kept in `file`, before the link
/// starts, and keeps it there from now on; `failed` hears whether each write
/// failed. Call within a Tokio runtime.
pub fn take_back(
    file: FrontierFile,
    link: &mut Link,
    failed: impl Fn(bool) + Send + 'static,
) -> FrontierKeeper {
    let loaded = file.load();
    let lost = AtomicBool::new(loaded.is_err());
    if lost.load(Ordering::Relaxed) {
        failed(true);
    }
    if let Ok(Some(record)) = loaded {
        tracing::info!(
            "fleet link: taking back the work kept: mission `{}`, {} finished, last ended `{}`",
            record.executing_mission,
            record.completed_tasks.len(),
            record
                .last_failure
                .as_ref()
                .map_or("", |ended| ended.task_id.as_str())
        );
        link.restore(&record);
    }
    FrontierKeeper::start(file, link.kept(), move |now| {
        // The first write only puts an empty record in place of the one that was lost.
        failed(now || lost.swap(false, Ordering::Relaxed));
    })
}

/// The record in one data directory.
#[derive(Debug, Clone)]
pub struct FrontierFile {
    file: KeptFile<pb::RobotState>,
}

impl FrontierFile {
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            file: KeptFile::in_dir(dir, FILE, "kept work"),
        }
    }

    /// The record an earlier run kept; `None` when there is none.
    ///
    /// # Errors
    /// It cannot be read: the robot starts as one that kept nothing.
    pub fn load(&self) -> Result<Option<pb::RobotState>, Unreadable> {
        self.file.load()
    }

    /// Removes the record an earlier run kept, as a start that begins a new world
    /// does, and syncs the removal before returning. Nothing kept is nothing to
    /// remove.
    ///
    /// # Errors
    /// The file could not be removed, or its directory synced.
    pub async fn forget(&self) -> std::io::Result<()> {
        self.file.forget().await
    }

    /// Writes `record` in place of the one kept, synced to disk before returning.
    ///
    /// # Errors
    /// The file could not be written, synced or put in place.
    pub async fn save(&self, record: &pb::RobotState) -> std::io::Result<()> {
        self.file.save(record).await
    }
}

/// Keeps the record up to date: a task of its own writes each change handed to
/// [`keep`](Self::keep), the newest one should changes come faster than the disk
/// takes them. The task ends with the runtime, so a stop asked for waits on
/// [`flush`](Self::flush) first.
#[derive(Debug)]
pub struct FrontierKeeper {
    kept: watch::Sender<Option<pb::RobotState>>,
    /// The record last on disk; `None` until a write succeeds.
    written: watch::Receiver<Option<pb::RobotState>>,
    /// How many [`Unsettled`] are held.
    unsettled: Arc<watch::Sender<usize>>,
}

/// Held by a task's worker while it may yet hand the keeper a record from what the
/// runtime gave it, such as a path's end it has to read and report:
/// [`FrontierKeeper::flush`] waits until none is held. A worker lets it go once it
/// waits on something other than the runtime, or once the runtime is gone and
/// everything it sent is read.
#[derive(Debug)]
pub struct Unsettled(Arc<watch::Sender<usize>>);

impl Drop for Unsettled {
    fn drop(&mut self) {
        self.0.send_modify(|held| *held -= 1);
    }
}

impl FrontierKeeper {
    /// Starts writing `file`, `record` first. `failed` hears whether each write
    /// failed; a failed write is tried again until one succeeds. Call within a
    /// Tokio runtime.
    #[must_use]
    pub fn start(
        file: FrontierFile,
        record: pb::RobotState,
        failed: impl Fn(bool) + Send + 'static,
    ) -> Self {
        let kept = watch::Sender::new(Some(record));
        let (wrote, written) = watch::channel(None);
        tokio::spawn(file.file.write_newest(kept.subscribe(), failed, wrote));
        Self {
            kept,
            written,
            unsettled: Arc::new(watch::Sender::new(0)),
        }
    }

    /// Counts a task's worker that may yet hand a record, until it is dropped.
    #[must_use]
    pub fn unsettled(&self) -> Unsettled {
        self.unsettled.send_modify(|held| *held += 1);
        Unsettled(Arc::clone(&self.unsettled))
    }

    /// Waits, at most `within`, until no [`Unsettled`] is held and the newest
    /// record handed to [`keep`](Self::keep) is on disk. Returns whether it is.
    pub async fn flush(&self, within: Duration) -> bool {
        let mut unsettled = self.unsettled.subscribe();
        tokio::time::timeout(within, async {
            if unsettled.wait_for(|held| *held == 0).await.is_err() {
                return false;
            }
            KeptFile::newest_written(&self.kept, self.written.clone(), |a, b| a == b).await
        })
        .await
        .unwrap_or(false)
    }

    /// Hands the writer `record`, when it differs from the last one handed.
    pub fn keep(&self, record: pb::RobotState) {
        self.kept.send_if_modified(|held| {
            let changed = held.as_ref() != Some(&record);
            if changed {
                *held = Some(record);
            }
            changed
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("probe-kept-work-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn record(task: &str) -> pb::RobotState {
        pb::RobotState {
            executing_mission: "mission".to_owned(),
            completed_tasks: vec![task.to_owned()],
            ..pb::RobotState::default()
        }
    }

    async fn until(done: impl Fn() -> bool) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("in time");
    }

    #[tokio::test]
    async fn a_record_saved_reads_back_and_a_missing_or_broken_one_reads_as_none() {
        let dir = dir("load");
        let file = FrontierFile::in_dir(&dir);
        assert_eq!(file.load(), Ok(None), "nothing kept yet");
        file.save(&record("a")).await.unwrap();
        file.save(&record("b")).await.unwrap();
        assert_eq!(
            file.load(),
            Ok(Some(record("b"))),
            "the newest record replaces the one before"
        );
        std::fs::write(dir.join(FILE), [0xff; 7]).unwrap();
        assert_eq!(file.load(), Err(Unreadable), "a broken record is none");
        file.forget().await.unwrap();
        assert!(!dir.join(FILE).exists(), "forgotten");
        file.forget().await.unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_flush_returns_once_the_newest_record_is_on_disk_and_not_before() {
        let dir = dir("flush");
        let file = FrontierFile::in_dir(&dir);
        let keeper = FrontierKeeper::start(file.clone(), record("a"), |_| {});
        keeper.keep(record("b"));
        keeper.keep(record("c"));
        assert!(keeper.flush(Duration::from_secs(10)).await);
        assert_eq!(
            file.load(),
            Ok(Some(record("c"))),
            "the newest record is on disk once the flush returns"
        );

        let blocked = dir.join("blocked");
        std::fs::write(&blocked, b"").unwrap();
        let stuck = FrontierKeeper::start(FrontierFile::in_dir(&blocked), record("a"), |_| {});
        assert!(
            !stuck.flush(Duration::from_millis(300)).await,
            "a record no write can take is not on disk"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn the_keeper_writes_each_change_and_says_while_its_writes_fail() {
        let dir = dir("keeper");
        let file = FrontierFile::in_dir(&dir);
        let failed = Arc::new(AtomicBool::new(true));
        let heard = Arc::clone(&failed);
        let keeper = FrontierKeeper::start(file.clone(), record("a"), move |f| {
            heard.store(f, Ordering::SeqCst);
        });
        until(|| file.load() == Ok(Some(record("a")))).await;
        keeper.keep(record("b"));
        until(|| file.load() == Ok(Some(record("b")))).await;
        assert!(!failed.load(Ordering::SeqCst), "the writes succeeded");

        // A file stands where the directory should be: no write can succeed.
        let blocked = dir.join("blocked");
        std::fs::write(&blocked, b"").unwrap();
        let failing = Arc::new(AtomicBool::new(false));
        let heard = Arc::clone(&failing);
        let _keeper =
            FrontierKeeper::start(FrontierFile::in_dir(&blocked), record("a"), move |f| {
                heard.store(f, Ordering::SeqCst);
            });
        until(|| failing.load(Ordering::SeqCst)).await;
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
