//! One record the robot keeps on disk across its runs.
//!
//! It is written to a file beside it first and then over the old one, synced each
//! time: a power cut midway leaves the old record or the new one, never part of one.

use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::watch;

use crate::dock_marker::{blocking, sync_dir};

/// How long a write that failed waits before it is tried again.
const RETRY: Duration = Duration::from_secs(1);

/// A record an earlier run kept that cannot be read: what it held is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// The file of one record in the data directory.
#[derive(Debug)]
pub struct KeptFile<T> {
    path: PathBuf,
    /// What the record is, for the log.
    what: &'static str,
    record: PhantomData<fn() -> T>,
}

// Derived, it would ask the record to be `Clone` as well.
impl<T> Clone for KeptFile<T> {
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
            what: self.what,
            record: PhantomData,
        }
    }
}

impl<T: prost::Message + Default + Clone + PartialEq + Send + Sync + 'static> KeptFile<T> {
    #[must_use]
    pub fn in_dir(dir: &Path, name: &str, what: &'static str) -> Self {
        Self {
            path: dir.join(name),
            what,
            record: PhantomData,
        }
    }

    /// The record an earlier run kept; `None` when there is none.
    ///
    /// # Errors
    /// The record cannot be read, which is logged: the robot starts as one that kept
    /// nothing, and is to say so.
    pub fn load(&self) -> Result<Option<T>, Unreadable> {
        let unread = |e: &dyn std::fmt::Display| {
            tracing::warn!(
                "{} {}: {e}; starting without it",
                self.what,
                self.path.display()
            );
            Unreadable
        };
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(unread(&e)),
        };
        T::decode(bytes.as_slice())
            .map(Some)
            .map_err(|e| unread(&e))
    }

    /// Removes the record and syncs the removal before returning. Nothing kept is
    /// nothing to remove.
    ///
    /// # Errors
    /// The file could not be removed, or its directory synced.
    pub async fn forget(&self) -> std::io::Result<()> {
        let path = self.path.clone();
        blocking(move || match std::fs::remove_file(&path) {
            Ok(()) => sync_dir(&path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        })
        .await
    }

    /// Writes `record` in place of the one kept, synced to disk before returning.
    ///
    /// # Errors
    /// The file could not be written, synced or put in place.
    pub async fn save(&self, record: &T) -> std::io::Result<()> {
        let path = self.path.clone();
        let bytes = record.encode_to_vec();
        blocking(move || {
            let mut next = path.clone().into_os_string();
            next.push(".next");
            let mut file = std::fs::File::create(&next)?;
            std::io::Write::write_all(&mut file, &bytes)?;
            file.sync_all()?;
            std::fs::rename(&next, &path)?;
            sync_dir(&path)
        })
        .await
    }

    /// Waits until the newest record of `kept` is the one `written` last, as `same` tells,
    /// one that comes meanwhile included. Returns `false` once nothing writes any more.
    pub async fn newest_written(
        kept: &watch::Sender<Option<T>>,
        mut written: watch::Receiver<Option<T>>,
        same: impl Fn(Option<&T>, Option<&T>) -> bool,
    ) -> bool {
        loop {
            let wanted = kept.borrow().clone();
            if same(written.borrow_and_update().as_ref(), wanted.as_ref()) {
                return true;
            }
            if written.changed().await.is_err() {
                return false;
            }
        }
    }

    /// Writes the newest record of `seen` each time it changes, the one it holds now
    /// first, until the sender is gone; `None` is not written. `failed` hears whether
    /// each write failed; a failed write is tried again until one succeeds. `written`
    /// tells the record last on disk.
    pub async fn write_newest(
        self,
        mut seen: watch::Receiver<Option<T>>,
        failed: impl Fn(bool) + Send + 'static,
        written: watch::Sender<Option<T>>,
    ) {
        loop {
            let newest = seen.borrow_and_update().clone();
            if let Some(record) = newest {
                match self.save(&record).await {
                    Ok(()) => {
                        failed(false);
                        written.send_replace(Some(record));
                    }
                    Err(e) => {
                        failed(true);
                        tracing::warn!("{}: {e}; trying again", self.what);
                        tokio::time::sleep(RETRY).await;
                        if seen.has_changed().is_err() {
                            return;
                        }
                        continue;
                    }
                }
            }
            if seen.changed().await.is_err() {
                return;
            }
        }
    }
}
