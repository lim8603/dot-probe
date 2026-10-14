//! Whether the robot stands docked, kept on disk so the next start knows.
//!
//! The marker means "on the dock": it is written, naming the dock's contact node,
//! when the robot starts to drive into a dock, and removed once it has driven out
//! again: by the drive out of the dock, or by a drive the fleet sent that left that
//! contact node by a link out of it and ran to its end ([`left_by`]). A drive that
//! merely ends in a dock does not say the robot left one. A stop, a reset or a power
//! cut while docked leaves it, so the next start skips any step that would move the
//! robot inside equipment; so does a marker that cannot be read. It is written and
//! synced on the spot rather than with the minute's counters: a power cut that came
//! first would lose it. See ADR-090 and ADR-094.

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

    /// The marker stands, or cannot be read: a robot that cannot tell is taken to
    /// stand docked.
    #[must_use]
    pub fn stands(&self) -> bool {
        stands(std::fs::symlink_metadata(&self.path).map(drop))
    }

    /// The contact node the marker names; `None` for a marker that names none, as
    /// one written before markers named it, or that cannot be read.
    #[must_use]
    pub fn contact(&self) -> Option<String> {
        let named = std::fs::read_to_string(&self.path).ok()?;
        let named = named.trim();
        (!named.is_empty()).then(|| named.to_owned())
    }

    /// Writes the marker naming `contact`, the dock's contact node, and syncs it to
    /// disk before returning.
    ///
    /// # Errors
    /// The file or its directory could not be written or synced.
    pub async fn set(&self, contact: &str) -> std::io::Result<()> {
        let path = self.path.clone();
        let contact = contact.to_owned();
        blocking(move || {
            let mut file = std::fs::File::create(&path)?;
            std::io::Write::write_all(&mut file, contact.as_bytes())?;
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

/// Whether a drive the fleet sent, run to its end from node `leaves` by a link out
/// of it (`None` for one that left no node), takes the robot off the dock whose
/// contact node the marker names (`marked`). A marker that names none gives way to
/// any such drive, as before markers named one.
#[must_use]
pub fn left_by(marked: Option<&str>, leaves: Option<&str>) -> bool {
    marked.is_none_or(|contact| leaves == Some(contact))
}

/// Whether a marker stands, from what looking for its file gave.
fn stands(looked: std::io::Result<()>) -> bool {
    !matches!(looked, Err(e) if e.kind() == std::io::ErrorKind::NotFound)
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
        assert!(!marker.stands());
        assert_eq!(marker.contact(), None);
        marker.set("C1").await.unwrap();
        marker.set("C2").await.unwrap();
        let read = DockMarker::in_dir(&dir);
        assert!(read.stands(), "a new start reads it");
        assert_eq!(read.contact().as_deref(), Some("C2"));
        std::fs::write(dir.join(FILE), "").unwrap();
        assert!(marker.stands());
        assert_eq!(marker.contact(), None, "written before markers named one");
        marker.clear().await.unwrap();
        assert!(!marker.stands());
        marker.clear().await.unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_drive_away_from_the_contact_node_marked_leaves_the_dock() {
        assert!(left_by(Some("C"), Some("C")));
        assert!(!left_by(Some("C"), Some("E")), "it left another node");
        assert!(!left_by(Some("C"), None), "it left no node");
        assert!(left_by(None, Some("E")), "a marker naming none gives way");
        assert!(left_by(None, None));
    }

    #[test]
    fn a_marker_that_cannot_be_read_stands() {
        use std::io::{Error, ErrorKind};
        assert!(stands(Ok(())));
        assert!(!stands(Err(Error::from(ErrorKind::NotFound))));
        for kind in [ErrorKind::PermissionDenied, ErrorKind::Other] {
            assert!(stands(Err(Error::from(kind))), "{kind:?}");
        }
    }
}
