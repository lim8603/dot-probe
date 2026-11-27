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
//!
//! The robot's tasks run side by side, so a removal one task decided can reach the
//! disk after the next task wrote the marker again. Every write and removal takes
//! its turn, held until the disk has it, and a removal for a drive the fleet sent
//! goes ahead only if no write came since the drive ended ([`DockMarker::clear_left`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const FILE: &str = "docked";

/// The marker in one data directory. Copies share one order.
#[derive(Debug, Clone)]
pub struct DockMarker {
    path: PathBuf,
    order: Arc<Order>,
}

/// The order the marker's writes and removals pass in.
#[derive(Debug, Default)]
struct Order {
    /// Held from the start of a write or removal until the disk has it.
    turn: tokio::sync::Mutex<()>,
    /// Writes begun so far.
    writes: AtomicU64,
}

impl DockMarker {
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Self {
            path: dir.join(FILE),
            order: Arc::default(),
        }
    }

    /// How many writes have begun so far, for [`clear_left`](Self::clear_left).
    #[must_use]
    pub fn writes(&self) -> u64 {
        self.order.writes.load(Ordering::Acquire)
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
        contact_at(&self.path)
    }

    /// Writes the marker naming `contact`, the dock's contact node, and syncs it to
    /// disk before returning.
    ///
    /// # Errors
    /// The file or its directory could not be written or synced.
    pub async fn set(&self, contact: &str) -> std::io::Result<()> {
        let path = self.path.clone();
        let contact = contact.to_owned();
        let _turn = self.order.turn.lock().await;
        self.order.writes.fetch_add(1, Ordering::AcqRel);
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
        let _turn = self.order.turn.lock().await;
        blocking(move || remove(&path).map(drop)).await
    }

    /// Removes the marker for a drive the fleet sent that left node `leaves` (`None`
    /// for one that left no node) and ran to its end once `writes` writes had begun,
    /// as [`writes`](Self::writes) read then: only if the marker gives way to the
    /// drive ([`left_by`]) and no write has begun since, which would be a later
    /// docking's. Returns whether the marker was there to remove.
    ///
    /// # Errors
    /// The file could not be removed, or its directory synced.
    pub async fn clear_left(&self, writes: u64, leaves: Option<&str>) -> std::io::Result<bool> {
        let path = self.path.clone();
        let leaves = leaves.map(str::to_owned);
        let _turn = self.order.turn.lock().await;
        if self.writes() != writes {
            return Ok(false);
        }
        blocking(move || {
            let marked = stands(std::fs::symlink_metadata(&path).map(drop));
            if !marked || !left_by(contact_at(&path).as_deref(), leaves.as_deref()) {
                return Ok(false);
            }
            remove(&path)
        })
        .await
    }

    /// Holds the marker's turn, as a write or removal under way does.
    #[cfg(test)]
    pub(crate) async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.order.turn.lock().await
    }
}

/// Removes the file at `path` and syncs the removal; whether it was there.
fn remove(path: &Path) -> std::io::Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    }
    sync_dir(path).map(|()| true)
}

/// Whether a drive the fleet sent, run to its end from node `leaves` by a link out
/// of it (`None` for one that left no node), takes the robot off the dock whose
/// contact node the marker names (`marked`). A marker that names none gives way to
/// any such drive, as before markers named one.
#[must_use]
pub fn left_by(marked: Option<&str>, leaves: Option<&str>) -> bool {
    marked.is_none_or(|contact| leaves == Some(contact))
}

/// The contact node the marker at `path` names. See [`DockMarker::contact`].
fn contact_at(path: &Path) -> Option<String> {
    let named = std::fs::read_to_string(path).ok()?;
    let named = named.trim();
    (!named.is_empty()).then(|| named.to_owned())
}

/// Whether a marker stands, from what looking for its file gave.
fn stands(looked: std::io::Result<()>) -> bool {
    !matches!(looked, Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)?
}

/// Syncs the directory entry of `file`, so that its creation or removal survives a
/// power cut.
#[cfg(unix)]
pub(crate) fn sync_dir(file: &Path) -> std::io::Result<()> {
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
pub(crate) fn sync_dir(_file: &Path) -> std::io::Result<()> {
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

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("probe-dock-marker-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn a_drive_away_removes_the_marker_it_left() {
        let dir = scratch("left");
        let marker = DockMarker::in_dir(&dir);
        marker.set("C1").await.unwrap();

        let ended = marker.writes();
        assert!(
            !marker.clear_left(ended, Some("E")).await.unwrap(),
            "it left another node"
        );
        assert!(marker.stands());
        assert!(marker.clear_left(ended, Some("C1")).await.unwrap());
        assert!(!marker.stands());
        assert!(
            !marker.clear_left(ended, Some("C1")).await.unwrap(),
            "nothing left to remove"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A drive ends, the fleet cancels its task before the removal reaches the disk,
    /// and the next task docks: the late removal leaves the new marker.
    #[tokio::test]
    async fn a_removal_decided_before_the_next_docking_leaves_its_marker() {
        let dir = scratch("late");
        let marker = DockMarker::in_dir(&dir);
        marker.set("C1").await.unwrap();

        let ended = marker.writes();
        marker.set("C1").await.unwrap();
        assert!(!marker.clear_left(ended, Some("C1")).await.unwrap());
        assert!(marker.stands(), "the next docking's marker stands");
        assert_eq!(marker.contact().as_deref(), Some("C1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A removal under way holds the marker: a write waits for it, then stands.
    #[tokio::test]
    async fn a_write_waits_for_a_removal_under_way() {
        let dir = scratch("turn");
        let marker = DockMarker::in_dir(&dir);
        marker.set("C1").await.unwrap();
        let ended = marker.writes();

        let turn = marker.hold().await;
        let removal = tokio::spawn({
            let marker = marker.clone();
            async move { marker.clear_left(ended, Some("C1")).await }
        });
        let write = tokio::spawn({
            let marker = marker.clone();
            async move { marker.set("C2").await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(
            !removal.is_finished() && !write.is_finished(),
            "both wait their turn"
        );
        drop(turn);
        removal.await.unwrap().unwrap();
        write.await.unwrap().unwrap();

        assert!(marker.stands(), "the write stands whichever went first");
        assert_eq!(marker.contact().as_deref(), Some("C2"));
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
