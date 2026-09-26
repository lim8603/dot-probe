//! Which Solution server this host belongs to (ADR-047 Amendment 2).
//!
//! A Solution tells the agent when a person approves it; the agent keeps that on disk and
//! refuses a second server unless the approver asks to take the host over. So two servers
//! never command one host without someone having chosen that, and a scan from another server
//! sees whose host it is.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

use serde::{Deserialize, Serialize};

/// File that holds the enrollment, beside `agent-id`.
const FILE: &str = "enrollment.json";

/// The server this host belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    /// The server's own id; stable for the life of its database.
    pub server_id: String,
    /// What a person calls that server; shown to other servers' scans.
    pub server_name: String,
}

/// What an enrollment request came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Now (or still) this server's.
    Enrolled,
    /// Another server holds it and the request did not ask to take it over.
    HeldBy(Owner),
}

/// The enrollment, in memory and on disk.
#[derive(Debug, Default)]
pub struct Enrollment {
    path: Option<PathBuf>,
    owner: RwLock<Option<Owner>>,
}

impl Enrollment {
    /// Reads `dir/enrollment.json`; none yet is no owner.
    ///
    /// # Errors
    ///
    /// When the file exists but cannot be read or parsed. Starting as nobody's would let any
    /// server claim a host that was someone's.
    pub fn load(dir: &Path) -> io::Result<Self> {
        let path = dir.join(FILE);
        let owner = match fs::read(&path) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} is not an enrollment: {e}", path.display()),
                )
            })?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self {
            path: Some(path),
            owner: RwLock::new(owner),
        })
    }

    /// Kept in memory only (tests).
    #[must_use]
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// The current owner.
    #[must_use]
    pub fn owner(&self) -> Option<Owner> {
        self.owner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Enrolls `to`, or says who holds the host.
    ///
    /// # Errors
    ///
    /// When the enrollment cannot be written; memory is left as it was.
    pub fn enroll(&self, to: Owner, take_over: bool) -> io::Result<Verdict> {
        let mut owner = self.owner.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(current) = owner.as_ref()
            && current.server_id != to.server_id
            && !take_over
        {
            return Ok(Verdict::HeldBy(current.clone()));
        }
        if owner.as_ref() != Some(&to) {
            self.write(Some(&to))?;
            *owner = Some(to);
        }
        Ok(Verdict::Enrolled)
    }

    /// Lets go when `server_id` is the owner; false when it is not.
    ///
    /// # Errors
    ///
    /// When the file cannot be removed.
    pub fn leave(&self, server_id: &str) -> io::Result<bool> {
        let mut owner = self.owner.write().unwrap_or_else(PoisonError::into_inner);
        if owner.as_ref().is_none_or(|o| o.server_id != server_id) {
            return Ok(false);
        }
        self.write(None)?;
        *owner = None;
        Ok(true)
    }

    /// Replaces the file through a temporary one, so a crash leaves the old or the new.
    fn write(&self, owner: Option<&Owner>) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        match owner {
            None => match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Some(owner) => {
                let tmp = path.with_extension("json.tmp");
                let bytes = serde_json::to_vec_pretty(owner).map_err(io::Error::other)?;
                fs::write(&tmp, bytes)?;
                fs::rename(&tmp, path)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Enrollment, Owner, Verdict};

    fn owner(id: &str) -> Owner {
        Owner {
            server_id: id.to_owned(),
            server_name: format!("server {id}"),
        }
    }

    #[test]
    fn a_second_server_is_told_who_holds_the_host_unless_it_takes_it_over() {
        let e = Enrollment::in_memory();
        assert_eq!(e.enroll(owner("a"), false).unwrap(), Verdict::Enrolled);
        assert_eq!(
            e.enroll(owner("a"), false).unwrap(),
            Verdict::Enrolled,
            "again: still ours"
        );
        assert_eq!(
            e.enroll(owner("b"), false).unwrap(),
            Verdict::HeldBy(owner("a"))
        );
        assert_eq!(e.owner(), Some(owner("a")));
        assert_eq!(e.enroll(owner("b"), true).unwrap(), Verdict::Enrolled);
        assert_eq!(e.owner(), Some(owner("b")));
    }

    #[test]
    fn only_the_owner_lets_go() {
        let e = Enrollment::in_memory();
        e.enroll(owner("a"), false).unwrap();
        assert!(!e.leave("b").unwrap());
        assert!(e.leave("a").unwrap());
        assert_eq!(e.owner(), None);
    }

    #[test]
    fn the_enrollment_survives_a_restart_and_a_damaged_file_stops_the_start() {
        let dir = std::env::temp_dir().join(format!("probe-enroll-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Enrollment::load(&dir)
            .unwrap()
            .enroll(owner("a"), false)
            .unwrap();
        assert_eq!(Enrollment::load(&dir).unwrap().owner(), Some(owner("a")));

        Enrollment::load(&dir).unwrap().leave("a").unwrap();
        assert_eq!(Enrollment::load(&dir).unwrap().owner(), None);

        std::fs::write(dir.join("enrollment.json"), b"not json").unwrap();
        assert!(Enrollment::load(&dir).is_err());
    }
}
