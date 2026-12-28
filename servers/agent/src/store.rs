//! Where staged releases live.
//!
//! ```text
//! <data_dir>/releases/
//!   staging/<release_id>.part     <- being received; nothing here counts yet
//!   staging/<release_id>.hash     <- which build the piece belongs to
//!   <release_id>/artifact.bin     <- only what passed hash and signature checks
//!   <release_id>/meta.json        <- what was staged
//! ```
//!
//! # Why receiving and keeping are separate places
//!
//! Transfers break. Writing in place would make a half-received file look like a staged
//! release, and the next install would unpack it. A file moves only at the moment it passes
//! verification, so being under `releases/<id>/` itself means *this was verified*.
//!
//! A piece cut off by the link is kept and resumed. Resuming is safe because the hash covers
//! the held bytes and the new ones alike: a piece resumed from the wrong place fails it, costs
//! one fresh transfer, and is never installed.
//!
//! It is still verified again right before installing: it may have changed while on disk,
//! and the agent does not take even its own directory as evidence (ADR-047).
//!
//! # Installs do not live here
//!
//! An install goes under the host's install root as version directories plus a pointer file
//! (see [`crate::manifest`]). That makes rollback a pointer move rather than a file copy.
//! Symlinks are not used because Windows needs privileges for them: if installing tripped
//! over OS policy, the host would lose its means of repair.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Directory, under the data directory, where staged releases live.
pub const RELEASES_DIR: &str = "releases";

/// Where a release sits while it is being received.
pub const STAGING_DIR: &str = "staging";

/// Metadata file name of one release.
pub const META_FILE: &str = "meta.json";

/// Artifact file name of one release.
pub const ARTIFACT_FILE: &str = "artifact.bin";

/// A piece a broken transfer left in staging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partial {
    /// Bytes held.
    pub bytes: u64,
    /// SHA-256 (hex) of the whole build the piece was received for.
    pub package_hash: String,
}

/// One staged release.
///
/// The signature is kept with it. The re-verification right before installing uses it, and
/// Solution may be unreachable by then: the delegate finishes what it was delegated even
/// when cut off from above (ADR-048).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedRelease {
    /// Which release.
    pub release_id: String,
    /// Which managed program this is a new version of. When empty, the install command decides.
    #[serde(default)]
    pub package_name: String,
    /// Version of the staged release.
    #[serde(default)]
    pub version: String,
    /// SHA-256 (hex).
    pub package_hash: String,
    /// Ed25519 signature (hex).
    pub signature: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// When it was received (RFC 3339) — for people; the order is `staged_seq`.
    pub staged_at: String,
    /// Order of receipt, set by [`ReleaseStore::commit`]: picks the newest when one
    /// package is staged twice. Not the wall clock, which may step back. 0 on
    /// entries written before it existed, which are older than any numbered one.
    #[serde(default)]
    pub staged_seq: u64,
}

/// A problem while handling the store.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The file tree could not be created or moved.
    #[error("release store at {path}: {source}")]
    Io {
        /// Which path.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// The metadata cannot be read.
    #[error("release metadata at {path} is not valid JSON: {source}")]
    Malformed {
        /// Which file.
        path: PathBuf,
        /// Cause.
        source: serde_json::Error,
    },
    /// The release id cannot be used as a path.
    #[error("release id `{0}` cannot be used as a directory name")]
    BadReleaseId(String),
}

/// The staged releases.
#[derive(Debug, Clone)]
pub struct ReleaseStore {
    root: PathBuf,
}

impl ReleaseStore {
    /// Opens under the data directory. Directories are created when needed.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join(RELEASES_DIR),
        }
    }

    /// Root path.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where a file being received goes.
    ///
    /// # Errors
    ///
    /// [`StoreError::BadReleaseId`] when the id cannot be used as a path segment.
    pub fn staging_path(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        let id = safe_id(release_id)?;
        Ok(self.root.join(STAGING_DIR).join(format!("{id}.part")))
    }

    /// Directory where a verified release lives.
    ///
    /// # Errors
    ///
    /// [`StoreError::BadReleaseId`] when the id cannot be used as a path segment.
    pub fn release_dir(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        Ok(self.root.join(safe_id(release_id)?))
    }

    /// Prepares to receive from zero: creates `staging/` and clears any leftover piece.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] when the directory cannot be created or the leftover removed.
    pub fn begin(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        let staging = self.root.join(STAGING_DIR);
        std::fs::create_dir_all(&staging).map_err(|source| StoreError::Io {
            path: staging.clone(),
            source,
        })?;
        let path = self.staging_path(release_id)?;
        for leftover in [path.clone(), self.hold_path(release_id)?] {
            if leftover.exists() {
                std::fs::remove_file(&leftover).map_err(|source| StoreError::Io {
                    path: leftover.clone(),
                    source,
                })?;
            }
        }
        Ok(path)
    }

    /// Records which build the piece being received belongs to, so that only a transfer of
    /// the same build resumes it.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] when the record cannot be written.
    pub fn hold(&self, release_id: &str, package_hash: &str) -> Result<(), StoreError> {
        let path = self.hold_path(release_id)?;
        std::fs::write(&path, package_hash.trim()).map_err(|source| StoreError::Io { path, source })
    }

    /// The piece a broken transfer left, if it says which build it belongs to. A piece
    /// without that record is not resumable and reads as none.
    #[must_use]
    pub fn partial(&self, release_id: &str) -> Option<Partial> {
        let package_hash = std::fs::read_to_string(self.hold_path(release_id).ok()?).ok()?;
        let bytes = std::fs::metadata(self.staging_path(release_id).ok()?)
            .ok()?
            .len();
        let package_hash = package_hash.trim().to_owned();
        (!package_hash.is_empty()).then_some(Partial {
            bytes,
            package_hash,
        })
    }

    fn hold_path(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        let id = safe_id(release_id)?;
        Ok(self.root.join(STAGING_DIR).join(format!("{id}.hash")))
    }

    /// Moves a verified piece into place and writes its metadata, numbered after
    /// every release already staged.
    ///
    /// # Errors
    ///
    /// [`StoreError::Io`] when it cannot be moved or the metadata cannot be written.
    pub fn commit(&self, meta: &StagedRelease) -> Result<PathBuf, StoreError> {
        let meta = &StagedRelease {
            staged_seq: self.all().iter().map(|m| m.staged_seq).max().unwrap_or(0) + 1,
            ..meta.clone()
        };
        let staged = self.staging_path(&meta.release_id)?;
        let dir = self.release_dir(&meta.release_id)?;
        std::fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;

        let artifact = dir.join(ARTIFACT_FILE);
        // The same release can be received again (say, after a failed install). `rename` fails
        // on Windows when the target exists, so it is cleared first.
        if artifact.exists() {
            std::fs::remove_file(&artifact).map_err(|source| StoreError::Io {
                path: artifact.clone(),
                source,
            })?;
        }
        std::fs::rename(&staged, &artifact).map_err(|source| StoreError::Io {
            path: artifact.clone(),
            source,
        })?;
        if let Ok(hold) = self.hold_path(&meta.release_id) {
            let _ = std::fs::remove_file(hold);
        }

        let meta_path = dir.join(META_FILE);
        let body = serde_json::to_string_pretty(meta).map_err(|source| StoreError::Malformed {
            path: meta_path.clone(),
            source,
        })?;
        crate::files::write_atomic(&meta_path, body.as_bytes()).map_err(|source| {
            StoreError::Io {
                path: meta_path,
                source,
            }
        })?;
        Ok(artifact)
    }

    /// Clears a partial receipt. Stays quiet on failure: a failure is already being reported,
    /// and piling a cleanup failure on top would bury the original reason.
    pub fn discard(&self, release_id: &str) {
        for path in [self.staging_path(release_id), self.hold_path(release_id)]
            .into_iter()
            .flatten()
        {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Whether this release is staged.
    ///
    /// # Errors
    ///
    /// [`StoreError::Malformed`] when the metadata cannot be read.
    pub fn staged(&self, release_id: &str) -> Result<Option<StagedRelease>, StoreError> {
        let dir = self.release_dir(release_id)?;
        read_meta(&dir.join(META_FILE))
    }

    /// Every staged release, oldest first. Unreadable entries are skipped but logged: if one
    /// broken entry hid the rest, the host could neither install nor be diagnosed.
    #[must_use]
    pub fn all(&self) -> Vec<StagedRelease> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut staged = Vec::new();
        for entry in entries.flatten() {
            if entry.file_name() == STAGING_DIR {
                continue;
            }
            let meta_path = entry.path().join(META_FILE);
            match read_meta(&meta_path) {
                Ok(Some(meta)) => staged.push(meta),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(path = %meta_path.display(), error = %e, "agent: unreadable staged release");
                }
            }
        }
        staged.sort_by(|a, b| (a.staged_seq, &a.staged_at).cmp(&(b.staged_seq, &b.staged_at)));
        staged
    }

    /// The most recently staged release with this package name.
    #[must_use]
    pub fn latest_for(&self, package_name: &str) -> Option<StagedRelease> {
        self.all()
            .into_iter()
            .rfind(|meta| meta.package_name == package_name)
    }
}

fn read_meta(path: &Path) -> Result<Option<StagedRelease>, StoreError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StoreError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|source| StoreError::Malformed {
            path: path.to_path_buf(),
            source,
        })
}

/// Whether the id can be used as a path segment.
///
/// This is the gate where a remote string becomes a path. A single `..` could drop files
/// outside the data directory, and the sender being authenticated does not exempt it from
/// this check: an authenticated side's mistake is still a mistake.
fn safe_id(release_id: &str) -> Result<&str, StoreError> {
    let id = release_id.trim();
    let bad = id.is_empty()
        || id == "."
        || id == ".."
        || id == STAGING_DIR
        || id
            .chars()
            .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control());
    if bad {
        return Err(StoreError::BadReleaseId(release_id.to_owned()));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("probe-agent-store-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn meta(release_id: &str, package: &str, version: &str, at: &str) -> StagedRelease {
        StagedRelease {
            release_id: release_id.to_owned(),
            package_name: package.to_owned(),
            version: version.to_owned(),
            package_hash: "abc".to_owned(),
            signature: "def".to_owned(),
            size_bytes: 3,
            staged_at: at.to_owned(),
            staged_seq: 0,
        }
    }

    #[test]
    fn a_committed_release_is_readable_and_the_staging_slot_is_empty() {
        let dir = temp_dir("commit");
        let store = ReleaseStore::new(&dir);

        let part = store.begin("rel-1").expect("staging");
        std::fs::write(&part, b"abc").expect("write");
        let artifact = store
            .commit(&meta(
                "rel-1",
                "probe-robot",
                "1.2.0",
                "2026-08-08T00:00:00Z",
            ))
            .expect("commit");

        assert_eq!(std::fs::read(&artifact).expect("artifact"), b"abc");
        assert!(!part.exists(), "staging slot must be empty after a commit");
        let staged = store.staged("rel-1").expect("meta").expect("present");
        assert_eq!(staged.version, "1.2.0");
    }

    #[test]
    fn nothing_staged_is_not_an_error() {
        let dir = temp_dir("empty");
        let store = ReleaseStore::new(&dir);
        assert!(store.staged("rel-x").expect("read").is_none());
        assert!(store.all().is_empty());
        assert!(store.latest_for("probe-robot").is_none());
    }

    #[test]
    fn the_latest_staged_release_wins_for_a_package() {
        let dir = temp_dir("latest");
        let store = ReleaseStore::new(&dir);

        for (id, version, at) in [
            ("rel-old", "1.0.0", "2026-08-01T00:00:00Z"),
            ("rel-new", "1.1.0", "2026-08-07T00:00:00Z"),
        ] {
            std::fs::write(store.begin(id).expect("staging"), b"x").expect("write");
            store
                .commit(&meta(id, "probe-robot", version, at))
                .expect("commit");
        }

        assert_eq!(
            store.latest_for("probe-robot").expect("staged").version,
            "1.1.0"
        );
        // Nothing from another package is mixed in.
        assert!(store.latest_for("probe-fleet").is_none());
    }

    /// A clock stepped back between two receipts does not make the older one
    /// look newest.
    #[test]
    fn the_latest_staged_release_wins_even_when_the_clock_stepped_back() {
        let dir = temp_dir("stepback");
        let store = ReleaseStore::new(&dir);
        for (id, version, at) in [
            ("rel-a", "1.0.0", "2026-10-25T02:30:00Z"),
            ("rel-b", "1.1.0", "2026-10-25T01:45:00Z"),
        ] {
            std::fs::write(store.begin(id).expect("staging"), b"x").expect("write");
            store
                .commit(&meta(id, "probe-robot", version, at))
                .expect("commit");
        }
        assert_eq!(
            store.latest_for("probe-robot").expect("staged").version,
            "1.1.0",
            "received last, although its clock reads earlier"
        );
    }

    #[test]
    fn a_half_received_file_never_looks_staged() {
        let dir = temp_dir("partial");
        let store = ReleaseStore::new(&dir);
        std::fs::write(store.begin("rel-2").expect("staging"), b"half").expect("write");

        assert!(store.staged("rel-2").expect("read").is_none());
        store.discard("rel-2");
        assert!(!store.staging_path("rel-2").expect("path").exists());
    }

    /// A piece resumes only while it records its build, and a fresh start or a commit
    /// forgets it.
    #[test]
    fn a_piece_is_resumable_only_while_it_names_its_build() {
        let dir = temp_dir("partial-hold");
        let store = ReleaseStore::new(&dir);
        std::fs::write(store.begin("rel-4").expect("staging"), b"half").expect("write");
        assert!(store.partial("rel-4").is_none(), "no build recorded yet");

        store.hold("rel-4", "abc").expect("hold");
        assert_eq!(
            store.partial("rel-4"),
            Some(Partial {
                bytes: 4,
                package_hash: "abc".to_owned()
            })
        );

        store.begin("rel-4").expect("fresh start");
        assert!(store.partial("rel-4").is_none(), "a fresh start forgets it");

        std::fs::write(store.begin("rel-4").expect("staging"), b"abc").expect("write");
        store.hold("rel-4", "abc").expect("hold");
        store
            .commit(&meta("rel-4", "p", "1.0.0", "2026-08-01T00:00:00Z"))
            .expect("commit");
        assert!(store.partial("rel-4").is_none(), "a commit forgets it");
    }

    /// A remote string cannot leave the data directory.
    #[test]
    fn a_release_id_cannot_escape_the_data_directory() {
        let dir = temp_dir("escape");
        let store = ReleaseStore::new(&dir);
        for evil in ["..", "../outside", r"..\outside", "a/b", "", "staging"] {
            assert!(
                matches!(store.release_dir(evil), Err(StoreError::BadReleaseId(_))),
                "`{evil}` must be refused"
            );
        }
    }

    #[test]
    fn re_receiving_the_same_release_replaces_it() {
        let dir = temp_dir("replace");
        let store = ReleaseStore::new(&dir);

        std::fs::write(store.begin("rel-3").expect("staging"), b"first").expect("write");
        store
            .commit(&meta("rel-3", "p", "1.0.0", "2026-08-01T00:00:00Z"))
            .expect("commit");
        std::fs::write(store.begin("rel-3").expect("staging"), b"second").expect("write");
        let artifact = store
            .commit(&meta("rel-3", "p", "1.0.1", "2026-08-02T00:00:00Z"))
            .expect("commit again");

        assert_eq!(std::fs::read(artifact).expect("artifact"), b"second");
        assert_eq!(
            store
                .staged("rel-3")
                .expect("meta")
                .expect("present")
                .version,
            "1.0.1"
        );
    }
}
