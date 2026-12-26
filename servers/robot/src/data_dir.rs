//! Where the robot keeps what must outlive the program: its lifetime counters,
//! whether it stood docked when it stopped, the work it last reported and the
//! settings its fleet set.
//!
//! The drive server runs from a directory per installed version, so a file kept
//! beside it would be lost on a new version, a rollback or a reinstall. The data
//! directory is an absolute path outside the install root instead: `ROBOT_DATA_DIR`
//! when set, otherwise the operating system's place for a service's state. See
//! ADR-091.

use std::path::{Path, PathBuf};

/// The variable naming the data directory.
pub const ENV: &str = "ROBOT_DATA_DIR";

/// The lifetime-counter store's file in the data directory.
pub const STORE_FILE: &str = "robot.sqlite";

/// The data directory, ready to write to.
#[derive(Debug, Clone)]
pub struct DataDir {
    path: PathBuf,
}

impl DataDir {
    /// The directory at `path`, created when absent.
    ///
    /// # Errors
    /// The directory cannot be created; the error names it.
    pub fn at(path: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("data directory {}: {e}", path.display()))?;
        Ok(Self { path })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The lifetime-counter store's file.
    #[must_use]
    pub fn store_file(&self) -> PathBuf {
        self.path.join(STORE_FILE)
    }

    /// The name the host boot this directory last saw is recorded under: one per
    /// directory, so two drive servers on one host, as in a drill, each count their
    /// own. On Windows the record is a registry key named by it, not a file here.
    #[must_use]
    pub fn boot_marker(&self) -> String {
        let path = std::fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        // FNV-1a: stable across runs and platforms, which the std hasher does not promise.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in path.to_string_lossy().as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("robot-server-{hash:016x}")
    }
}

/// The data directory's path: `ROBOT_DATA_DIR` when set and not blank, otherwise the
/// default. Read before the robot starts, so a bad value stops the start.
///
/// # Errors
/// `ROBOT_DATA_DIR` is not an absolute path. The agent starts the drive server in its
/// version's directory, so a relative one would keep a separate store per version.
pub fn configured() -> Result<PathBuf, String> {
    resolve(std::env::var_os(ENV))
}

fn resolve(var: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    let Some(path) = var
        .filter(|v| !v.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
    else {
        return Ok(default_dir());
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(format!(
            "{ENV} `{}` is not an absolute path: the drive server runs from its version's \
             directory, so a relative one would keep the counters and the dock marker apart \
             per version",
            path.display()
        ))
    }
}

/// The operating system's place for a service's state.
#[must_use]
pub fn default_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("ProgramData")
            .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from)
            .join("probe")
            .join("robot")
    }
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Library/Application Support/probe/robot")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        PathBuf::from("/var/lib/probe/robot")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_wins_and_a_blank_one_means_the_default() {
        let absolute = std::env::temp_dir().join("robot");
        assert_eq!(
            resolve(Some(absolute.clone().into_os_string())),
            Ok(absolute)
        );
        assert_eq!(resolve(Some("  ".into())), Ok(default_dir()));
        assert_eq!(resolve(None), Ok(default_dir()));
    }

    #[test]
    fn a_relative_path_is_refused_by_name() {
        for relative in ["data", "../data", "./data", "C:data", r"\data"] {
            let refused = resolve(Some(relative.into())).unwrap_err();
            assert!(
                refused.starts_with(ENV) && refused.contains(relative),
                "{refused}"
            );
        }
    }

    #[test]
    fn each_directory_records_its_own_boot() {
        let a = DataDir {
            path: PathBuf::from("/var/lib/probe/robot"),
        };
        let b = DataDir {
            path: PathBuf::from("/var/lib/probe/robot-b"),
        };
        assert_ne!(a.boot_marker(), b.boot_marker());
        assert_eq!(a.boot_marker(), a.clone().boot_marker());
        assert!(
            a.boot_marker()
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        );
    }

    #[test]
    fn the_default_is_absolute() {
        assert!(default_dir().is_absolute());
    }
}
