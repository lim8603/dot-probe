//! `fleet-serve db-rejoin`: turning this host's old primary ledger database into the
//! standby of the other host's. See ADR-081 D9 and ADR-083.
//!
//! The witness decides that this host's database is the old primary and has the host's
//! agent run this command; the command only carries the rejoin out and reports what it did.
//! It runs stop → rewind → start, and when the rewind fails, a fresh copy instead of the
//! rewind.
//!
//! Only data comes in as arguments (the two databases). How the database is stopped,
//! started, rewound and copied is this host's configuration, read from the environment the
//! fleet install runs with, so a caller cannot turn this command into a way of running
//! anything it likes:
//!
//! | Variable | Default |
//! |---|---|
//! | `FLEET_DB_STOP` · `FLEET_DB_START` · `FLEET_DB_REWIND` · `FLEET_DB_BASEBACKUP` | `pg_ctl` · `pg_rewind` · `pg_basebackup` (a JSON array of program and arguments; `{data_dir}`, `{peer_url}` and `{bin_dir}` are filled in) |
//! | `FLEET_DB_DATA_DIR` | the database's own `data_directory` |
//! | `FLEET_DB_BIN_DIR` | tools found on PATH |
//!
//! The last line printed is the outcome as JSON ([`Rejoined`]); the exit code is 0 unless
//! the rejoin failed. A database already in recovery is left alone: the command is safe to
//! repeat.
//!
//! Before stopping anything the command checks the two databases itself: this one must be
//! the primary on the timeline the witness judged (`--from`) and the other a primary ahead
//! of it. The witness judges from what the fleets report, and a report can be wrong or
//! forged; what the databases say now cannot, so a wrong judgement stops here instead of
//! dropping a primary's commits.
//!
//! Rewinding drops what the old primary wrote past the divergence. With synchronous
//! replication those are only writes nobody was told were committed; the outcome says how
//! much was dropped.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sqlx::Connection as _;

/// How long one database read may take.
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// How long stopping or starting the database may take.
const SERVICE_TIMEOUT: Duration = Duration::from_mins(2);

/// How long a rewind or a fresh copy may take.
const COPY_TIMEOUT: Duration = Duration::from_hours(1);

/// How this host's database is stopped, started, rewound and copied. Empty commands take
/// the defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Commands {
    /// Stops the database cleanly (a rewind needs a clean shutdown).
    pub stop: Vec<String>,
    /// Starts it again, a standby by then.
    pub start: Vec<String>,
    /// Rewinds it onto the other database and leaves it a standby of it.
    pub rewind: Vec<String>,
    /// Copies the other database afresh, as a standby of it.
    pub basebackup: Vec<String>,
    /// Empty: the database's own `data_directory`.
    pub data_dir: String,
    /// Empty: the tools are found on PATH.
    pub bin_dir: String,
}

impl Commands {
    /// Reads the commands from the environment (see the module docs).
    ///
    /// # Errors
    ///
    /// A command variable that is not a JSON array of strings.
    pub fn from_env() -> Result<Self, String> {
        let words = |name: &str| -> Result<Vec<String>, String> {
            match std::env::var(name) {
                Ok(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw)
                    .map_err(|e| format!("{name} is not a JSON array of strings: {e}")),
                _ => Ok(Vec::new()),
            }
        };
        Ok(Self {
            stop: words("FLEET_DB_STOP")?,
            start: words("FLEET_DB_START")?,
            rewind: words("FLEET_DB_REWIND")?,
            basebackup: words("FLEET_DB_BASEBACKUP")?,
            data_dir: std::env::var("FLEET_DB_DATA_DIR").unwrap_or_default(),
            bin_dir: std::env::var("FLEET_DB_BIN_DIR").unwrap_or_default(),
        })
    }
}

/// One of the four commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// [`Commands::stop`].
    Stop,
    /// [`Commands::start`].
    Start,
    /// [`Commands::rewind`].
    Rewind,
    /// [`Commands::basebackup`].
    Basebackup,
}

/// The program and arguments of `step`, placeholders filled in.
#[must_use]
pub fn command(commands: &Commands, step: Step, data_dir: &str, peer_url: &str) -> Vec<String> {
    let given = match step {
        Step::Stop => &commands.stop,
        Step::Start => &commands.start,
        Step::Rewind => &commands.rewind,
        Step::Basebackup => &commands.basebackup,
    };
    let tool = |name: &str| {
        if commands.bin_dir.is_empty() {
            name.to_owned()
        } else {
            PathBuf::from(&commands.bin_dir)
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
                .replace("{bin_dir}", &commands.bin_dir)
        })
        .collect()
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

/// Where `pg_rewind` says the two histories parted: its line "servers diverged at WAL
/// location X/Y on timeline N".
#[must_use]
pub fn divergence(output: &str) -> Option<u64> {
    output.lines().find_map(|line| {
        let rest = line.split("diverged at WAL location ").nth(1)?;
        parse_lsn(rest.split_whitespace().next()?)
    })
}

/// What the rejoin did, printed as the last line. Empty fields are left out of the line
/// and read back as empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rejoined {
    /// `rewind`, `basebackup`, `none` (already a standby) or `failed`.
    pub how: String,
    /// The old primary's timeline before the rejoin; 0 when it could not be read.
    pub timeline: u32,
    /// Where the two histories parted (`X/Y`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diverged_lsn: Option<String>,
    /// Where the old primary's WAL had got to before it stopped (`X/Y`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_end_lsn: Option<String>,
    /// WAL the old primary had past the divergence, when both ends are known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discarded_bytes: Option<u64>,
    /// Why it failed, or what fell back.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

impl Rejoined {
    fn failed(timeline: u32, detail: String) -> Self {
        Self {
            how: "failed".to_owned(),
            timeline,
            detail,
            ..Self::default()
        }
    }

    /// Fills in the drop from the two ends.
    fn with_ends(mut self, diverged: Option<u64>, old_end: Option<u64>) -> Self {
        self.diverged_lsn = diverged.map(format_lsn);
        self.old_end_lsn = old_end.map(format_lsn);
        self.discarded_bytes = diverged
            .zip(old_end)
            .map(|(diverged, end)| end.saturating_sub(diverged));
        self
    }
}

/// This host's database as the rejoin reads it first.
struct Local {
    in_recovery: bool,
    timeline: u32,
    end_lsn: Option<u64>,
    data_directory: String,
}

async fn read_local(url: &str) -> Result<Local, String> {
    read_database(url, "this host's database").await
}

async fn read_database(url: &str, which: &str) -> Result<Local, String> {
    let read = async {
        let mut conn = sqlx::PgConnection::connect(url).await?;
        let (in_recovery, walfile, end, data_directory): (
            bool,
            Option<String>,
            Option<String>,
            String,
        ) = sqlx::query_as(
            "SELECT pg_is_in_recovery(),
                    CASE WHEN pg_is_in_recovery() THEN NULL
                         ELSE pg_walfile_name(pg_current_wal_lsn()) END,
                    CASE WHEN pg_is_in_recovery() THEN NULL
                         ELSE pg_current_wal_insert_lsn()::text END,
                    current_setting('data_directory')",
        )
        .fetch_one(&mut conn)
        .await?;
        let _ = conn.close().await;
        Ok::<_, sqlx::Error>(Local {
            in_recovery,
            timeline: walfile
                .as_deref()
                .and_then(timeline_of_walfile)
                .unwrap_or(0),
            end_lsn: end.as_deref().and_then(parse_lsn),
            data_directory,
        })
    };
    match tokio::time::timeout(READ_TIMEOUT, read).await {
        Ok(Ok(local)) => Ok(local),
        Ok(Err(e)) => Err(format!("cannot read {which}: {e}")),
        Err(_) => Err(format!("{which} did not answer")),
    }
}

/// Runs `words` (program, then arguments); the output on success, the reason otherwise.
async fn run(words: &[String], timeout: Duration) -> Result<String, String> {
    let Some((program, args)) = words.split_first() else {
        return Err("empty command".to_owned());
    };
    let mut command = tokio::process::Command::new(program);
    command.args(args).kill_on_drop(true);
    let out = match tokio::time::timeout(timeout, command.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => return Err(format!("{program}: {e}")),
        Err(_) => return Err(format!("{program}: no end within {}s", timeout.as_secs())),
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        Ok(text)
    } else {
        Err(format!(
            "{program} failed ({}): {}",
            out.status,
            text.trim()
        ))
    }
}

/// A fresh copy of the other database into `data_dir`. With the default command the old
/// files are moved aside first (`pg_basebackup` wants an empty directory) and moved back
/// when the copy fails, so the database can at least start again.
async fn copy(commands: &Commands, data_dir: &str, words: &[String]) -> Result<(), String> {
    if !commands.basebackup.is_empty() {
        return run(words, COPY_TIMEOUT).await.map(drop);
    }
    let dir = PathBuf::from(data_dir);
    let aside = PathBuf::from(format!("{data_dir}.before-rejoin"));
    if aside.exists() {
        std::fs::remove_dir_all(&aside)
            .map_err(|e| format!("cannot clear {}: {e}", aside.display()))?;
    }
    std::fs::rename(&dir, &aside)
        .map_err(|e| format!("cannot move {} aside: {e}", dir.display()))?;
    match run(words, COPY_TIMEOUT).await {
        Ok(_) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            if let Err(back) = std::fs::rename(&aside, &dir) {
                return Err(format!(
                    "{e}; the old files stay at {}: {back}",
                    aside.display()
                ));
            }
            Err(e)
        }
    }
}

/// Whether this host's database `local` is the old primary on timeline `from` and `peer` the
/// primary it follows; the reason to leave it alone otherwise.
fn may_rejoin(from: u32, local: &Local, peer: &Local) -> Result<(), String> {
    if local.timeline != from {
        return Err(format!(
            "this host's database is a primary on timeline {}, not the old primary on timeline \
            {from} the witness judged — left alone",
            local.timeline
        ));
    }
    if peer.in_recovery {
        return Err(
            "the other database is a standby, not a primary to follow — left alone".to_owned(),
        );
    }
    if peer.timeline <= local.timeline {
        return Err(format!(
            "the other database is on timeline {}, not ahead of this one on {} — left alone",
            peer.timeline, local.timeline
        ));
    }
    Ok(())
}

/// Rejoins the database at `local_url`, the old primary on timeline `from`, as the standby
/// of the one at `peer_url`.
pub async fn rejoin(local_url: &str, peer_url: &str, from: u32, commands: &Commands) -> Rejoined {
    let local = match read_local(local_url).await {
        Ok(local) => local,
        Err(e) => return Rejoined::failed(0, e),
    };
    if local.in_recovery {
        return Rejoined {
            how: "none".to_owned(),
            detail: "already a standby".to_owned(),
            ..Rejoined::default()
        };
    }
    let checked = match read_database(peer_url, "the other database").await {
        Ok(peer) => may_rejoin(from, &local, &peer),
        Err(e) => Err(e),
    };
    if let Err(e) = checked {
        return Rejoined::failed(local.timeline, e);
    }
    let data_dir = if commands.data_dir.is_empty() {
        local.data_directory.clone()
    } else {
        commands.data_dir.clone()
    };
    let step = |step| command(commands, step, &data_dir, peer_url);

    if let Err(e) = run(&step(Step::Stop), SERVICE_TIMEOUT).await {
        return Rejoined::failed(local.timeline, e);
    }
    let mut outcome = match run(&step(Step::Rewind), COPY_TIMEOUT).await {
        Ok(out) => Rejoined {
            how: "rewind".to_owned(),
            timeline: local.timeline,
            ..Rejoined::default()
        }
        // "no rewind required": nothing was written past the divergence.
        .with_ends(divergence(&out).or(local.end_lsn), local.end_lsn),
        Err(rewind) => {
            tracing::warn!("db-rejoin: rewind failed, taking a fresh copy: {rewind}");
            match copy(commands, &data_dir, &step(Step::Basebackup)).await {
                Ok(()) => Rejoined {
                    how: "basebackup".to_owned(),
                    timeline: local.timeline,
                    detail: format!("the rewind failed: {rewind}"),
                    ..Rejoined::default()
                }
                .with_ends(None, local.end_lsn),
                Err(e) => Rejoined::failed(
                    local.timeline,
                    format!("the rewind failed: {rewind}; the copy failed: {e}"),
                )
                .with_ends(None, local.end_lsn),
            }
        }
    };
    if let Err(e) = run(&step(Step::Start), SERVICE_TIMEOUT).await {
        "failed".clone_into(&mut outcome.how);
        outcome.detail = if outcome.detail.is_empty() {
            e
        } else {
            format!("{}; {e}", outcome.detail)
        };
    }
    outcome
}

/// `fleet-serve db-rejoin --local <url> --peer <url> --from <timeline>`: runs [`rejoin`],
/// prints the outcome as the last line and returns the exit code.
pub async fn cli(args: &[String]) -> i32 {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_default()
    };
    let (local, peer) = (value("--local"), value("--peer"));
    let from = value("--from").parse::<u32>().ok().filter(|t| *t > 0);
    let outcome = match from {
        Some(from) if !local.is_empty() && !peer.is_empty() => match Commands::from_env() {
            Ok(commands) => rejoin(&local, &peer, from, &commands).await,
            Err(e) => Rejoined::failed(0, e),
        },
        _ => Rejoined::failed(
            0,
            "usage: db-rejoin --local <url> --peer <url> --from <timeline>".to_owned(),
        ),
    };
    println!(
        "{}",
        serde_json::to_string(&outcome).unwrap_or_else(|_| "{\"how\":\"failed\"}".to_owned())
    );
    i32::from(outcome.how == "failed")
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_divergence_comes_from_pg_rewinds_own_line_and_sets_the_drop() {
        let out = "pg_rewind: connected to server\n\
                   pg_rewind: servers diverged at WAL location 0/3000148 on timeline 1\n\
                   pg_rewind: Done!\n";
        assert_eq!(divergence(out), Some(0x0300_0148));
        assert_eq!(divergence("pg_rewind: no rewind required"), None);
        let done = Rejoined::default().with_ends(Some(0x0300_0148), Some(0x0300_0248));
        assert_eq!(done.discarded_bytes, Some(0x100));
        assert_eq!(done.diverged_lsn.as_deref(), Some("0/3000148"));
        assert_eq!(
            Rejoined::default().with_ends(None, Some(1)).discarded_bytes,
            None
        );
    }

    #[test]
    fn commands_default_to_the_postgresql_tools_and_take_the_hosts_own() {
        let mut commands = Commands::default();
        assert_eq!(
            command(&commands, Step::Rewind, "/pg", "postgres://b/db"),
            [
                "pg_rewind",
                "--target-pgdata=/pg",
                "--source-server=postgres://b/db",
                "--write-recovery-conf",
                "--progress"
            ]
        );
        commands.bin_dir = "/usr/lib/pg/bin".to_owned();
        let stop = command(&commands, Step::Stop, "/pg", "");
        assert!(stop[0].ends_with("pg_ctl") && stop[0].starts_with("/usr/lib/pg/bin"));
        assert_eq!(stop[1..], ["-D", "/pg", "stop", "-m", "fast", "-w"]);
        commands.start = vec!["docker".into(), "start".into(), "db-{data_dir}".into()];
        assert_eq!(
            command(&commands, Step::Start, "a", ""),
            ["docker", "start", "db-a"]
        );
    }

    fn db(in_recovery: bool, timeline: u32) -> Local {
        Local {
            in_recovery,
            timeline,
            end_lsn: None,
            data_directory: String::new(),
        }
    }

    #[test]
    fn only_the_judged_old_primary_behind_a_primary_is_rejoined() {
        assert_eq!(may_rejoin(1, &db(false, 1), &db(false, 2)), Ok(()));
        // A report that named the wrong database or the wrong timeline.
        let wrong = may_rejoin(1, &db(false, 2), &db(false, 3)).unwrap_err();
        assert!(wrong.contains("timeline 2"), "{wrong}");
        // Nothing ahead to follow: the lease holder's own primary, or two equal histories.
        assert!(may_rejoin(2, &db(false, 2), &db(true, 0)).is_err());
        assert!(may_rejoin(2, &db(false, 2), &db(false, 2)).is_err());
        assert!(may_rejoin(2, &db(false, 2), &db(false, 1)).is_err());
    }

    #[test]
    fn the_outcome_line_is_json_the_witness_reads() {
        let line = serde_json::to_string(&Rejoined {
            how: "rewind".to_owned(),
            timeline: 1,
            ..Rejoined::default()
        })
        .unwrap();
        assert_eq!(line, r#"{"how":"rewind","timeline":1}"#);
        let back: Rejoined = serde_json::from_str(&line).unwrap();
        assert_eq!(back.how, "rewind");
    }
}
