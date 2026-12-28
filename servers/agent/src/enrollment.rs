//! Which Solution server this host belongs to (ADR-047 Amendment 2).
//!
//! A Solution tells the agent when a person approves it; the agent keeps that on disk and
//! refuses a second server unless the approver asks to take the host over. So two servers
//! never command one host without someone having chosen that, and a scan from another server
//! sees whose host it is.
//!
//! The owner's id is no proof of being the owner: every scan shows it. Enrolling hands the
//! owner a token instead, and commands, a later enrollment and letting go are judged by it.
//! Only its hash is kept here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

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

/// The owner with the hash of the token it was handed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Held {
    #[serde(flatten)]
    owner: Owner,
    /// Hex SHA-256 of the owner's token. A file without this field cannot be read.
    token_sha256: String,
}

impl Held {
    fn proven_by(&self, token: Option<&str>) -> bool {
        token.is_some_and(|t| !self.token_sha256.is_empty() && digest(t) == self.token_sha256)
    }
}

/// What an enrollment request came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Now (or still) this server's; `token` is handed out when this enrollment made it the
    /// owner, `None` when it already was and proved it.
    Enrolled {
        /// The owner's new token.
        token: Option<String>,
    },
    /// Another server holds it, or its owner's id came without its token, and the request did
    /// not ask to take it over.
    HeldBy(Owner),
}

fn digest(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// 244 random bits (two version-4 UUIDs), as hex.
fn new_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// The enrollment, in memory and on disk.
#[derive(Debug, Default)]
pub struct Enrollment {
    path: Option<PathBuf>,
    held: RwLock<Option<Held>>,
}

/// Who holds a host whose enrollment file cannot be read.
///
/// Its id is empty, which no server enrolls under, so no token proves it and only a
/// take-over, which a person chooses, writes the file again.
const UNREADABLE_SERVER_NAME: &str = "an unreadable enrollment file";

impl Enrollment {
    /// Reads `dir/enrollment.json`; none yet is no owner.
    ///
    /// A file that exists but cannot be read or parsed is held by an owner nobody knows
    /// ([`UNREADABLE_SERVER_NAME`]). Starting as nobody's would let any server claim a host
    /// that was someone's, and not starting would take the host's software, health and
    /// discovery down with it, the very paths needed to see and fix it.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let held = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(held) => Some(held),
                Err(e) => Some(Self::unreadable(&path, &e)),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => Some(Self::unreadable(&path, &e)),
        };
        Self {
            path: Some(path),
            held: RwLock::new(held),
        }
    }

    fn unreadable(path: &Path, error: &dyn std::fmt::Display) -> Held {
        tracing::error!(
            path = %path.display(),
            %error,
            "agent: the enrollment cannot be read; the host takes no commands until a server \
             takes it over"
        );
        Held {
            owner: Owner {
                server_id: String::new(),
                server_name: UNREADABLE_SERVER_NAME.to_owned(),
            },
            token_sha256: String::new(),
        }
    }

    /// Kept in memory only (tests).
    #[must_use]
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// The current owner.
    #[must_use]
    pub fn owner(&self) -> Option<Owner> {
        self.held
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|h| h.owner.clone())
    }

    /// Whether `token` is the owner's; a host enrolled with nobody takes anyone. `Err` names
    /// the owner.
    ///
    /// # Errors
    ///
    /// The owner, when `token` is not its.
    pub fn check(&self, token: Option<&str>) -> Result<(), Owner> {
        match self
            .held
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            Some(held) if !held.proven_by(token) => Err(held.owner.clone()),
            _ => Ok(()),
        }
    }

    /// Enrolls `to`, or says who holds the host. The owner enrolling again proves itself with
    /// `token`; without it, only a take-over moves the host (and hands a new token).
    ///
    /// # Errors
    ///
    /// When the enrollment cannot be written; memory is left as it was.
    pub fn enroll(&self, to: Owner, take_over: bool, token: Option<&str>) -> io::Result<Verdict> {
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        let keeps = match held.as_ref() {
            None => false,
            Some(_) if take_over => false,
            Some(h) if h.owner.server_id != to.server_id => {
                return Ok(Verdict::HeldBy(h.owner.clone()));
            }
            Some(h) if h.proven_by(token) => true,
            Some(h) => return Ok(Verdict::HeldBy(h.owner.clone())),
        };
        let (next, handed) = if keeps {
            let current = held.as_ref().map(|h| h.token_sha256.clone());
            (
                Held {
                    owner: to,
                    token_sha256: current.unwrap_or_default(),
                },
                None,
            )
        } else {
            let token = new_token();
            (
                Held {
                    owner: to,
                    token_sha256: digest(&token),
                },
                Some(token),
            )
        };
        if held.as_ref() != Some(&next) {
            self.write(Some(&next))?;
            *held = Some(next);
        }
        Ok(Verdict::Enrolled { token: handed })
    }

    /// Lets go when `token` is the owner's; false when it is not.
    ///
    /// # Errors
    ///
    /// When the file cannot be removed.
    pub fn leave(&self, token: Option<&str>) -> io::Result<bool> {
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        if !held.as_ref().is_some_and(|h| h.proven_by(token)) {
            return Ok(false);
        }
        self.write(None)?;
        *held = None;
        Ok(true)
    }

    /// Replaces the file through a temporary one, so a crash leaves the old or the new.
    fn write(&self, held: Option<&Held>) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        match held {
            None => match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            Some(held) => {
                let bytes = serde_json::to_vec_pretty(held).map_err(io::Error::other)?;
                crate::files::write_atomic(path, &bytes)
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

    fn token(verdict: Verdict) -> String {
        match verdict {
            Verdict::Enrolled { token: Some(t) } => t,
            other => panic!("no token handed: {other:?}"),
        }
    }

    #[test]
    fn a_second_server_is_told_who_holds_the_host_unless_it_takes_it_over() {
        let e = Enrollment::in_memory();
        let a = token(e.enroll(owner("a"), false, None).unwrap());
        assert_eq!(
            e.enroll(owner("a"), false, Some(&a)).unwrap(),
            Verdict::Enrolled { token: None },
            "again with its token: still ours, same token"
        );
        assert_eq!(
            e.enroll(owner("a"), false, None).unwrap(),
            Verdict::HeldBy(owner("a")),
            "the id alone proves nothing"
        );
        assert_eq!(
            e.enroll(owner("b"), false, None).unwrap(),
            Verdict::HeldBy(owner("a"))
        );
        assert_eq!(e.owner(), Some(owner("a")));
        let b = token(e.enroll(owner("b"), true, None).unwrap());
        assert_ne!(a, b);
        assert_eq!(e.owner(), Some(owner("b")));
        assert_eq!(e.check(Some(&a)), Err(owner("b")), "the old token is void");
        assert_eq!(e.check(Some(&b)), Ok(()));
    }

    #[test]
    fn only_the_owner_lets_go() {
        let e = Enrollment::in_memory();
        assert_eq!(e.check(None), Ok(()), "nobody's host takes anyone");
        let a = token(e.enroll(owner("a"), false, None).unwrap());
        assert!(!e.leave(None).unwrap());
        assert!(!e.leave(Some("guess")).unwrap());
        assert!(e.leave(Some(&a)).unwrap());
        assert_eq!(e.owner(), None);
    }

    #[test]
    fn the_enrollment_survives_a_restart_and_a_damaged_file_holds_the_host() {
        let dir = std::env::temp_dir().join(format!("probe-enroll-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = token(
            Enrollment::load(&dir)
                .enroll(owner("a"), false, None)
                .unwrap(),
        );
        let loaded = Enrollment::load(&dir);
        assert_eq!(loaded.owner(), Some(owner("a")));
        assert_eq!(
            loaded.check(Some(&a)),
            Ok(()),
            "the token outlives a restart"
        );
        let written = std::fs::read_to_string(dir.join("enrollment.json")).unwrap();
        assert!(!written.contains(&a), "only its hash is kept");

        Enrollment::load(&dir).leave(Some(&a)).unwrap();
        assert_eq!(Enrollment::load(&dir).owner(), None);

        // A damaged file: held by nobody known, so no command and no plain enrollment gets
        // in, and a take-over writes the file again.
        std::fs::write(dir.join("enrollment.json"), b"not json").unwrap();
        let damaged = Enrollment::load(&dir);
        assert!(damaged.owner().is_some_and(|o| o.server_id.is_empty()));
        assert!(damaged.check(None).is_err());
        assert!(damaged.check(Some("")).is_err());
        assert!(matches!(
            damaged.enroll(owner("b"), false, None).unwrap(),
            Verdict::HeldBy(_)
        ));
        assert!(!damaged.leave(None).unwrap());
        token(damaged.enroll(owner("b"), true, None).unwrap());
        assert_eq!(Enrollment::load(&dir).owner(), Some(owner("b")));
    }

    #[test]
    fn a_file_without_a_token_is_unreadable_and_holds_the_host_until_taken_over() {
        let dir = std::env::temp_dir().join(format!("probe-enroll-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("enrollment.json"),
            br#"{"server_id":"a","server_name":"server a"}"#,
        )
        .unwrap();
        let e = Enrollment::load(&dir);
        assert!(
            e.owner().is_some_and(|o| o.server_id.is_empty()),
            "a file with no token is held by nobody known"
        );
        assert!(e.check(None).is_err(), "it commands nothing");
        assert!(e.check(Some("")).is_err());
        assert!(
            matches!(
                e.enroll(owner("a"), false, None).unwrap(),
                Verdict::HeldBy(_)
            ),
            "the id it names is not enough to be handed a token"
        );
        token(e.enroll(owner("a"), true, None).unwrap());
        assert_eq!(Enrollment::load(&dir).owner(), Some(owner("a")));
    }

    #[test]
    fn a_file_with_an_empty_token_proves_nobody() {
        let dir = std::env::temp_dir().join(format!("probe-enroll-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("enrollment.json"),
            br#"{"server_id":"a","server_name":"server a","token_sha256":""}"#,
        )
        .unwrap();
        let e = Enrollment::load(&dir);
        assert!(e.check(None).is_err());
        assert!(e.check(Some("")).is_err());
        assert!(matches!(
            e.enroll(owner("a"), false, None).unwrap(),
            Verdict::HeldBy(_)
        ));
    }
}
