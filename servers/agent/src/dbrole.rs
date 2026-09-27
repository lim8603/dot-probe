//! This host's ledger database in a fleet pair that keeps a database per host.
//! See ADR-081 D9.
//!
//! When the active fleet's host fails, the other fleet promotes its own
//! database, and the old primary is left a primary nobody writes: the pair runs
//! with no standby until it rejoins. Rejoining is host work — stopping the
//! database, rewinding its files — so the agent does it, and it does it without
//! the server: the role is kept on disk and the judgement uses the two databases
//! alone.
//!
//! `pg_promote()` starts a new timeline, so the promoted database's timeline is
//! past the old primary's. Both primaries and the other one's timeline ahead is
//! the old primary's mark — but only when the fleet that took the lease did the
//! promoting, which it records in `ledger.db_promotions`. A database promoted by
//! anything else may be past a primary that is still written, and rewinding that
//! one would drop commits somebody was told about; the agent only says so, as it
//! does for equal timelines with both primaries (both were promoted — a real
//! split no machine should settle).
//!
//! Rewinding drops what the old primary wrote past the divergence. With
//! synchronous replication those are only writes nobody was told were committed,
//! and the agent records how much it dropped (see [`Rejoined`]).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// File, under the data directory, that keeps the role.
pub const ROLE_FILE: &str = "database-role.json";

/// Commands that stop, start, rewind and copy this host's database. Empty takes
/// the default; `{data_dir}`, `{peer_url}` and `{bin_dir}` are filled in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Control {
    /// Stops the database cleanly (a rewind needs a clean shutdown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop: Vec<String>,
    /// Starts it again, a standby by then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start: Vec<String>,
    /// Rewinds it onto the other database and leaves it a standby of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rewind: Vec<String>,
    /// Copies the other database afresh when the rewind fails, as a standby of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub basebackup: Vec<String>,
    /// Empty: the database's own `data_directory`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data_dir: String,
    /// Empty: the tools are found on PATH.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bin_dir: String,
}

/// The role the server gave this host's database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseRole {
    /// This host's database, as the other host reaches it.
    pub local_url: String,
    /// The other host's database: the source of a rewind and the primary to
    /// stream from afterwards.
    pub peer_url: String,
    /// How this host's database is handled.
    #[serde(default)]
    pub control: Control,
}

impl DatabaseRole {
    /// Checks the two URLs are `postgres://` URLs and name different databases.
    ///
    /// # Errors
    ///
    /// The reason one is not.
    pub fn validate(&self) -> Result<(), String> {
        for (name, url) in [("local_url", &self.local_url), ("peer_url", &self.peer_url)] {
            if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
                return Err(format!("{name} is not a PostgreSQL URL"));
            }
        }
        if self.local_url == self.peer_url {
            return Err("local_url and peer_url name the same database".to_owned());
        }
        Ok(())
    }
}

/// The role kept at `data_dir`, if any. An unreadable file counts as none, with
/// a warning: the server sends the role again.
#[must_use]
pub fn load(data_dir: &Path) -> Option<DatabaseRole> {
    let path = data_dir.join(ROLE_FILE);
    let text = std::fs::read_to_string(&path).ok()?;
    match serde_json::from_str(&text) {
        Ok(role) => Some(role),
        Err(e) => {
            tracing::warn!(path = %path.display(), "database role: unreadable, ignored: {e}");
            None
        }
    }
}

/// Keeps `role` at `data_dir`; `None` removes it.
///
/// # Errors
///
/// The file could not be written or removed.
pub fn save(data_dir: &Path, role: Option<&DatabaseRole>) -> std::io::Result<()> {
    let path = data_dir.join(ROLE_FILE);
    match role {
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
        Some(role) => {
            std::fs::create_dir_all(data_dir)?;
            let bytes = serde_json::to_vec_pretty(role).map_err(std::io::Error::other)?;
            crate::files::write_atomic(&path, &bytes)
        }
    }
}

/// One database as a check reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    /// A standby replaying WAL.
    pub in_recovery: bool,
    /// Its timeline; read on a primary only.
    pub timeline: u32,
    /// Where a primary's WAL has got to; read on a primary only.
    pub end_lsn: u64,
    /// The fleet that took the lease recorded its timeline; read on a primary only.
    pub promoted_by_lease: bool,
}

/// What the two databases come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgement {
    /// Nothing for this host to do: a standby already, the newer primary, or a
    /// database that did not answer.
    Keep,
    /// This database is the old primary: the fleet that took the lease promoted
    /// the other past it.
    OldPrimary {
        /// This database's timeline.
        from: u32,
        /// The other's.
        to: u32,
    },
    /// The other was promoted past this one, but not by the fleet that took the
    /// lease: this one may still be written.
    Unexplained {
        /// This database's timeline.
        from: u32,
        /// The other's.
        to: u32,
    },
    /// Both are primaries on one timeline: both were promoted.
    Split {
        /// The timeline both are on.
        timeline: u32,
    },
}

/// Judge this host's database `local` against the other host's `peer`; `None`
/// is one that did not answer, which never leads to touching anything.
#[must_use]
pub fn judge(local: Option<Side>, peer: Option<Side>) -> Judgement {
    match (local, peer) {
        (Some(l), Some(p)) if !l.in_recovery && !p.in_recovery => {
            match p.timeline.cmp(&l.timeline) {
                std::cmp::Ordering::Greater if p.promoted_by_lease => Judgement::OldPrimary {
                    from: l.timeline,
                    to: p.timeline,
                },
                std::cmp::Ordering::Greater => Judgement::Unexplained {
                    from: l.timeline,
                    to: p.timeline,
                },
                std::cmp::Ordering::Equal => Judgement::Split {
                    timeline: l.timeline,
                },
                std::cmp::Ordering::Less => Judgement::Keep,
            }
        }
        _ => Judgement::Keep,
    }
}

/// How many times longer a [`Judgement::Unexplained`] must hold than the
/// others: the fleet records its promotion right after it, or after migrating a
/// ledger that had no record table yet, and a legitimate failover should not
/// read as an unexplained one in between.
pub const UNEXPLAINED_HOLD: u32 = 12;

/// Acts on a judgement only once it held for `needed` checks in a row: a
/// database read in the moment of a promotion can look either way.
#[derive(Debug)]
pub struct Streak {
    needed: u32,
    last: Judgement,
    count: u32,
}

impl Streak {
    /// A streak that acts after `needed` equal judgements.
    #[must_use]
    pub fn new(needed: u32) -> Self {
        Self {
            needed,
            last: Judgement::Keep,
            count: 0,
        }
    }

    /// Records `now` and returns it once it has held long enough.
    pub fn observe(&mut self, now: Judgement) -> Option<Judgement> {
        if now == self.last {
            self.count = self.count.saturating_add(1);
        } else {
            self.last = now;
            self.count = 1;
        }
        let needed = match now {
            Judgement::Unexplained { .. } => self.needed.saturating_mul(UNEXPLAINED_HOLD),
            _ => self.needed,
        };
        (now != Judgement::Keep && self.count >= needed).then_some(now)
    }
}

/// The timeline in a WAL file name (its first eight hex digits).
#[must_use]
pub fn timeline_of_walfile(name: &str) -> Option<u32> {
    u32::from_str_radix(name.get(..8)?, 16).ok()
}

/// An LSN (`X/Y`) as one number.
#[must_use]
pub fn parse_lsn(text: &str) -> Option<u64> {
    let (hi, lo) = text.trim().split_once('/')?;
    Some((u64::from_str_radix(hi, 16).ok()? << 32) | u64::from_str_radix(lo, 16).ok()?)
}

/// An LSN in the `X/Y` form the database writes.
#[must_use]
pub fn format_lsn(lsn: u64) -> String {
    format!("{:X}/{:X}", lsn >> 32, lsn & 0xFFFF_FFFF)
}

/// Where `pg_rewind` says the two histories parted: its line "servers diverged
/// at WAL location X/Y on timeline N".
#[must_use]
pub fn divergence(output: &str) -> Option<u64> {
    output.lines().find_map(|line| {
        let rest = line.split("diverged at WAL location ").nth(1)?;
        parse_lsn(rest.split_whitespace().next()?)
    })
}

/// How the old primary rejoined, as it is recorded on the new primary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejoined {
    /// `rewind`, `basebackup` or `failed`.
    pub how: &'static str,
    /// The old primary's timeline.
    pub timeline_from: u32,
    /// The new primary's.
    pub timeline_to: u32,
    /// Where the two histories parted.
    pub diverged_lsn: Option<u64>,
    /// Where the old primary's WAL had got to before it stopped.
    pub old_end_lsn: Option<u64>,
    /// Why it failed, or what fell back.
    pub detail: String,
}

impl Rejoined {
    /// Two databases left to a person: nothing was rewound, and `detail` says why.
    #[must_use]
    pub fn unsettled(timeline_from: u32, timeline_to: u32, detail: String) -> Self {
        Self {
            how: "failed",
            timeline_from,
            timeline_to,
            diverged_lsn: None,
            old_end_lsn: None,
            detail,
        }
    }

    /// WAL the old primary had past the divergence, when both ends are known.
    #[must_use]
    pub fn discarded_bytes(&self) -> Option<u64> {
        Some(self.old_end_lsn?.saturating_sub(self.diverged_lsn?))
    }
}

/// One of the four commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// [`Control::stop`].
    Stop,
    /// [`Control::start`].
    Start,
    /// [`Control::rewind`].
    Rewind,
    /// [`Control::basebackup`].
    Basebackup,
}

/// The program and arguments of `step`, placeholders filled in.
#[must_use]
pub fn command(control: &Control, step: Step, data_dir: &str, peer_url: &str) -> Vec<String> {
    let given = match step {
        Step::Stop => &control.stop,
        Step::Start => &control.start,
        Step::Rewind => &control.rewind,
        Step::Basebackup => &control.basebackup,
    };
    let tool = |name: &str| {
        if control.bin_dir.is_empty() {
            name.to_owned()
        } else {
            PathBuf::from(&control.bin_dir)
                .join(name)
                .to_string_lossy()
                .into_owned()
        }
    };
    let default = || -> Vec<String> {
        let args: &[&str] = match step {
            Step::Stop => &["-D", "{data_dir}", "stop", "-m", "fast", "-w"],
            Step::Start => &[
                "-D",
                "{data_dir}",
                "start",
                "-w",
                "-l",
                "{data_dir}/rejoin.log",
            ],
            Step::Rewind => &[
                "--target-pgdata={data_dir}",
                "--source-server={peer_url}",
                "--write-recovery-conf",
                "--progress",
            ],
            Step::Basebackup => &[
                "-d",
                "{peer_url}",
                "-D",
                "{data_dir}",
                "--write-recovery-conf",
                "--wal-method=stream",
                "--checkpoint=fast",
            ],
        };
        let program = match step {
            Step::Stop | Step::Start => tool("pg_ctl"),
            Step::Rewind => tool("pg_rewind"),
            Step::Basebackup => tool("pg_basebackup"),
        };
        std::iter::once(program)
            .chain(args.iter().map(|a| (*a).to_owned()))
            .collect()
    };
    let words = if given.is_empty() {
        default()
    } else {
        given.clone()
    };
    words
        .into_iter()
        .map(|w| {
            w.replace("{data_dir}", data_dir)
                .replace("{peer_url}", peer_url)
                .replace("{bin_dir}", &control.bin_dir)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary(timeline: u32) -> Side {
        Side {
            in_recovery: false,
            timeline,
            end_lsn: 0,
            promoted_by_lease: true,
        }
    }

    fn standby() -> Side {
        Side {
            in_recovery: true,
            timeline: 0,
            end_lsn: 0,
            promoted_by_lease: false,
        }
    }

    #[test]
    fn only_a_primary_behind_another_primarys_timeline_is_the_old_one() {
        assert_eq!(
            judge(Some(primary(1)), Some(primary(2))),
            Judgement::OldPrimary { from: 1, to: 2 }
        );
        assert_eq!(
            judge(Some(primary(2)), Some(primary(1))),
            Judgement::Keep,
            "the newer one"
        );
        assert_eq!(
            judge(Some(primary(2)), Some(primary(2))),
            Judgement::Split { timeline: 2 }
        );
        assert_eq!(
            judge(Some(standby()), Some(primary(2))),
            Judgement::Keep,
            "already a standby"
        );
        assert_eq!(
            judge(Some(primary(1)), Some(standby())),
            Judgement::Keep,
            "the pair is whole"
        );
        assert_eq!(
            judge(Some(primary(1)), None),
            Judgement::Keep,
            "the other did not answer"
        );
        assert_eq!(
            judge(None, Some(primary(2))),
            Judgement::Keep,
            "this one did not answer"
        );
    }

    #[test]
    fn a_primary_is_rewound_only_onto_one_the_lease_promoted() {
        let promoted_by_hand = Side {
            promoted_by_lease: false,
            ..primary(2)
        };
        assert_eq!(
            judge(Some(primary(1)), Some(promoted_by_hand)),
            Judgement::Unexplained { from: 1, to: 2 }
        );
        let mut streak = Streak::new(2);
        let unexplained = Judgement::Unexplained { from: 1, to: 2 };
        for _ in 1..2 * UNEXPLAINED_HOLD {
            assert_eq!(streak.observe(unexplained), None);
        }
        assert_eq!(streak.observe(unexplained), Some(unexplained));
    }

    #[test]
    fn a_judgement_acts_only_once_it_held() {
        let old = Judgement::OldPrimary { from: 1, to: 2 };
        let mut streak = Streak::new(2);
        assert_eq!(streak.observe(old), None);
        assert_eq!(streak.observe(Judgement::Keep), None);
        assert_eq!(streak.observe(old), None, "the streak restarted");
        assert_eq!(streak.observe(old), Some(old));
        assert_eq!(streak.observe(Judgement::Keep), None);
    }

    #[test]
    fn timelines_and_lsns_read_as_postgresql_writes_them() {
        assert_eq!(timeline_of_walfile("000000020000000000000003"), Some(2));
        assert_eq!(timeline_of_walfile("0000000A"), Some(10));
        assert_eq!(timeline_of_walfile("xyz"), None);
        assert_eq!(parse_lsn("0/3000060"), Some(0x0300_0060));
        assert_eq!(parse_lsn("1/0"), Some(1 << 32));
        assert_eq!(format_lsn(0x1_0300_0060), "1/3000060");
        assert_eq!(parse_lsn("nonsense"), None);
    }

    #[test]
    fn the_divergence_comes_from_pg_rewinds_own_line() {
        let out = "pg_rewind: connected to server\n\
                   pg_rewind: servers diverged at WAL location 0/3000148 on timeline 1\n\
                   pg_rewind: rewinding from last common checkpoint at 0/2000060 on timeline 1\n\
                   pg_rewind: Done!\n";
        assert_eq!(divergence(out), Some(0x0300_0148));
        assert_eq!(divergence("pg_rewind: no rewind required"), None);
        let rejoined = Rejoined {
            how: "rewind",
            timeline_from: 1,
            timeline_to: 2,
            diverged_lsn: Some(0x0300_0148),
            old_end_lsn: Some(0x0300_0248),
            detail: String::new(),
        };
        assert_eq!(rejoined.discarded_bytes(), Some(0x100));
        assert_eq!(
            Rejoined {
                diverged_lsn: None,
                ..rejoined
            }
            .discarded_bytes(),
            None
        );
    }

    #[test]
    fn commands_default_to_the_postgresql_tools_and_take_overrides() {
        let mut control = Control::default();
        assert_eq!(
            command(&control, Step::Rewind, "/pg", "postgres://b/db"),
            [
                "pg_rewind",
                "--target-pgdata=/pg",
                "--source-server=postgres://b/db",
                "--write-recovery-conf",
                "--progress"
            ]
        );
        control.bin_dir = "/usr/lib/pg/bin".to_owned();
        let stop = command(&control, Step::Stop, "/pg", "");
        assert!(stop[0].ends_with("pg_ctl") && stop[0].starts_with("/usr/lib/pg/bin"));
        assert_eq!(stop[1..], ["-D", "/pg", "stop", "-m", "fast", "-w"]);
        control.start = vec!["docker".into(), "start".into(), "db-{data_dir}".into()];
        assert_eq!(
            command(&control, Step::Start, "a", ""),
            ["docker", "start", "db-a"]
        );
    }

    #[test]
    fn a_role_needs_two_different_postgresql_urls() {
        let role = |local: &str, peer: &str| DatabaseRole {
            local_url: local.to_owned(),
            peer_url: peer.to_owned(),
            control: Control::default(),
        };
        assert!(
            role("postgres://a/db", "postgresql://b/db")
                .validate()
                .is_ok()
        );
        assert!(role("mysql://a/db", "postgres://b/db").validate().is_err());
        assert!(
            role("postgres://a/db", "postgres://a/db")
                .validate()
                .is_err()
        );
    }

    #[test]
    fn a_kept_role_outlives_a_restart_and_can_be_ended() {
        let dir = std::env::temp_dir().join(format!("probe-dbrole-{}", uuid::Uuid::new_v4()));
        let role = DatabaseRole {
            local_url: "postgres://a/db".to_owned(),
            peer_url: "postgres://b/db".to_owned(),
            control: Control {
                data_dir: "/pg".to_owned(),
                ..Control::default()
            },
        };
        assert_eq!(load(&dir), None);
        save(&dir, Some(&role)).unwrap();
        assert_eq!(load(&dir), Some(role));
        save(&dir, None).unwrap();
        assert_eq!(load(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
