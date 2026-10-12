//! Whether the robot stands docked, kept on disk so the next start knows.
//!
//! The marker means "on the dock": it is written when the robot starts to drive
//! into a dock and removed only when it has driven out again. A stop, a reset or a
//! power cut while docked leaves it, so the next start skips any step that would
//! move the robot inside equipment. It is written and synced on the spot rather than
//! with the minute's counters: a power cut that came first would lose it. See
//! ADR-090.

use std::path::{Path, PathBuf};

const FILE: &str = "docked";

/// The marker in one data directory.
#[derive(Debug, Clone)]
pub struct DockMarker {
    path: PathBuf,
}

impl DockMarker {
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            path: dir.join(FILE),
        }
    }

    /// The marker stands.
    #[must_use]
    pub fn is_set(&self) -> bool {
        self.path.exists()
    }

    /// Writes the marker and syncs it to disk before returning.
    ///
    /// # Errors
    /// The file or its directory could not be written or synced.
    pub async fn set(&self) -> std::io::Result<()> {
        let path = self.path.clone();
        blocking(move || {
            let file = std::fs::File::create(&path)?;
            file.sync_all()?;
            sync_dir(&path)
        })
        .await
    }

    /// Removes the marker and syncs the removal before returning.
    ///
    /// # Errors
    /// The file could not be removed, or its directory synced.
    pub async fn clear(&self) -> std::io::Result<()> {
        let path = self.path.clone();
        blocking(move || {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(e),
            }
            sync_dir(&path)
        })
        .await
    }
}

async fn blocking(
    work: impl FnOnce() -> std::io::Result<()> + Send + 'static,
) -> std::io::Result<()> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)?
}

/// Syncs the directory entry of `file`, so that its creation or removal survives a
/// power cut.
#[cfg(unix)]
fn sync_dir(file: &Path) -> std::io::Result<()> {
    match file.parent() {
        Some(dir) => std::fs::File::open(dir)?.sync_all(),
        None => Ok(()),
    }
}

/// Windows offers no directory handle to sync; NTFS journals the entry itself.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the same signature as the Unix sync, which can fail"
)]
fn sync_dir(_file: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_marker_stands_until_cleared() {
        let dir = std::env::temp_dir().join(format!("probe-dock-marker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = DockMarker::in_dir(&dir);
        marker.clear().await.unwrap();
        assert!(!marker.is_set());
        marker.set().await.unwrap();
        marker.set().await.unwrap();
        assert!(DockMarker::in_dir(&dir).is_set(), "a new start reads it");
        marker.clear().await.unwrap();
        assert!(!marker.is_set());
        marker.clear().await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
