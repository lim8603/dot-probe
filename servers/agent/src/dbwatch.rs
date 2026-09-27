//! Watching this host's ledger database and rejoining it as the standby when it
//! is the old primary. The rules are in [`crate::dbrole`]; this is the running
//! side: the role as the server sets it, the check every few seconds, and the
//! rejoin itself.
//!
//! The rejoin runs stop → rewind → start, and when the rewind fails a fresh copy
//! instead. It is recorded on the new primary (`ledger.db_rejoins`), where the
//! active fleet raises the alarm; a record that could not be written is tried
//! again every check, since the database it tells about has moved on and will
//! not be judged the same way again. A rejoin that fails is not tried again
//! until the role is set again: retrying every few seconds would only stop and
//! start the database over and over.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use sqlx::Connection as _;

use crate::dbrole::{self, DatabaseRole, Judgement, Rejoined, Side, Step, Streak};

/// How often the two databases are read.
pub const CHECK_EVERY: Duration = Duration::from_secs(5);

/// Checks in a row a judgement must hold before the agent acts on it.
const CONFIRMATIONS: u32 = 2;

/// How long one database read may take.
const READ_TIMEOUT: Duration = Duration::from_secs(3);

/// How long stopping or starting the database may take.
const SERVICE_TIMEOUT: Duration = Duration::from_mins(2);

/// How long a rewind or a fresh copy may take.
const COPY_TIMEOUT: Duration = Duration::from_hours(1);

/// The role as the server set it, kept on disk and shared with the watch.
#[derive(Debug)]
pub struct RoleCell {
    data_dir: Option<PathBuf>,
    role: RwLock<Option<DatabaseRole>>,
    /// Set again after a failed rejoin, which lets the watch try once more.
    generation: std::sync::atomic::AtomicU64,
}

impl RoleCell {
    /// The role kept under `data_dir`, and where a new one is kept.
    #[must_use]
    pub fn on_disk(data_dir: &Path) -> Self {
        Self {
            role: RwLock::new(dbrole::load(data_dir)),
            data_dir: Some(data_dir.to_path_buf()),
            generation: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// A role that lives in memory only (tests).
    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            data_dir: None,
            role: RwLock::new(None),
            generation: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// The role now.
    #[must_use]
    pub fn get(&self) -> Option<DatabaseRole> {
        self.role
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Keeps `role` (`None` ends it) on disk first, then for the watch.
    ///
    /// # Errors
    ///
    /// The role could not be kept on disk; the one in force stays.
    pub fn set(&self, role: Option<DatabaseRole>) -> std::io::Result<()> {
        if let Some(dir) = &self.data_dir {
            dbrole::save(dir, role.as_ref())?;
        }
        *self
            .role
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = role;
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        Ok(())
    }
}

/// Reads one database: recovery, and on a primary its timeline, WAL end and
/// whether the fleet that took the lease recorded that timeline.
async fn read_side(url: &str) -> Option<Side> {
    let read = async {
        let mut conn = sqlx::PgConnection::connect(url).await?;
        let (in_recovery, walfile, end, recorded): (bool, Option<String>, Option<String>, bool) =
            sqlx::query_as(
                "SELECT pg_is_in_recovery(),
                        CASE WHEN pg_is_in_recovery() THEN NULL
                             ELSE pg_walfile_name(pg_current_wal_lsn()) END,
                        CASE WHEN pg_is_in_recovery() THEN NULL
                             ELSE pg_current_wal_insert_lsn()::text END,
                        to_regclass('ledger.db_promotions') IS NOT NULL",
            )
            .fetch_one(&mut conn)
            .await?;
        let timeline = walfile
            .as_deref()
            .and_then(dbrole::timeline_of_walfile)
            .unwrap_or(0);
        let promoted_by_lease = !in_recovery
            && recorded
            && sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM ledger.db_promotions WHERE timeline = $1)",
            )
            .bind(i64::from(timeline))
            .fetch_one(&mut conn)
            .await?;
        let _ = conn.close().await;
        Ok::<_, sqlx::Error>(Side {
            in_recovery,
            timeline,
            end_lsn: end.as_deref().and_then(dbrole::parse_lsn).unwrap_or(0),
            promoted_by_lease,
        })
    };
    match tokio::time::timeout(READ_TIMEOUT, read).await {
        Ok(Ok(side)) => Some(side),
        Ok(Err(e)) => {
            tracing::debug!("database watch: could not read a database: {e}");
            None
        }
        Err(_) => None,
    }
}

async fn data_directory(url: &str) -> Result<String, String> {
    let read = async {
        let mut conn = sqlx::PgConnection::connect(url).await?;
        let dir: String = sqlx::query_scalar("SELECT current_setting('data_directory')")
            .fetch_one(&mut conn)
            .await?;
        let _ = conn.close().await;
        Ok::<_, sqlx::Error>(dir)
    };
    match tokio::time::timeout(READ_TIMEOUT, read).await {
        Ok(Ok(dir)) => Ok(dir),
        Ok(Err(e)) => Err(format!("cannot read data_directory: {e}")),
        Err(_) => Err("cannot read data_directory: no answer".to_owned()),
    }
}

/// Runs `words` (program, then arguments); the output on success, the reason
/// otherwise.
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

/// Stops, rewinds (or copies) and starts this host's database onto `role.peer_url`.
async fn rejoin(role: &DatabaseRole, local: Side, from: u32, to: u32) -> Rejoined {
    let mut rejoined = Rejoined {
        how: "failed",
        timeline_from: from,
        timeline_to: to,
        diverged_lsn: None,
        old_end_lsn: (local.end_lsn > 0).then_some(local.end_lsn),
        detail: String::new(),
    };
    let data_dir = if role.control.data_dir.is_empty() {
        match data_directory(&role.local_url).await {
            Ok(dir) => dir,
            Err(e) => {
                rejoined.detail = e;
                return rejoined;
            }
        }
    } else {
        role.control.data_dir.clone()
    };
    let step = |step| dbrole::command(&role.control, step, &data_dir, &role.peer_url);

    if let Err(e) = run(&step(Step::Stop), SERVICE_TIMEOUT).await {
        rejoined.detail = e;
        return rejoined;
    }
    match run(&step(Step::Rewind), COPY_TIMEOUT).await {
        Ok(out) => {
            rejoined.how = "rewind";
            rejoined.diverged_lsn = dbrole::divergence(&out);
            if rejoined.diverged_lsn.is_none() {
                // "no rewind required": nothing was written past the divergence.
                rejoined.diverged_lsn = rejoined.old_end_lsn;
            }
        }
        Err(rewind) => {
            tracing::warn!("database watch: rewind failed, taking a fresh copy: {rewind}");
            match copy(role, &data_dir, &step(Step::Basebackup)).await {
                Ok(()) => {
                    rejoined.how = "basebackup";
                    rejoined.detail = format!("the rewind failed: {rewind}");
                }
                Err(e) => {
                    rejoined.detail = format!("the rewind failed: {rewind}; the copy failed: {e}");
                }
            }
        }
    }
    if let Err(e) = run(&step(Step::Start), SERVICE_TIMEOUT).await {
        rejoined.how = "failed";
        rejoined.detail = if rejoined.detail.is_empty() {
            e
        } else {
            format!("{}; {e}", rejoined.detail)
        };
    }
    rejoined
}

/// A fresh copy of the new primary into `data_dir`. With the default command the
/// old files are moved aside first (`pg_basebackup` wants an empty directory) and
/// moved back when the copy fails, so the database can at least start again.
async fn copy(role: &DatabaseRole, data_dir: &str, words: &[String]) -> Result<(), String> {
    if !role.control.basebackup.is_empty() {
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

/// Writes `rejoined` on the new primary, where the active fleet raises the alarm.
async fn record(peer_url: &str, host: &str, rejoined: &Rejoined) -> Result<(), String> {
    let write = async {
        let mut conn = sqlx::PgConnection::connect(peer_url).await?;
        sqlx::query(
            "INSERT INTO ledger.db_rejoins (host, how, timeline_from, timeline_to, diverged_lsn,
                                            old_end_lsn, discarded_bytes, detail)
             VALUES ($1, $2, $3, $4, $5::pg_lsn, $6::pg_lsn, $7, $8)",
        )
        .bind(host)
        .bind(rejoined.how)
        .bind(i64::from(rejoined.timeline_from))
        .bind(i64::from(rejoined.timeline_to))
        .bind(rejoined.diverged_lsn.map(dbrole::format_lsn))
        .bind(rejoined.old_end_lsn.map(dbrole::format_lsn))
        .bind(
            rejoined
                .discarded_bytes()
                .map(|b| i64::try_from(b).unwrap_or(i64::MAX)),
        )
        .bind(&rejoined.detail)
        .execute(&mut conn)
        .await?;
        let _ = conn.close().await;
        Ok::<_, sqlx::Error>(())
    };
    match tokio::time::timeout(READ_TIMEOUT * 2, write).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("no answer".to_owned()),
    }
}

/// Records waiting to be written, each to the database it belongs on.
#[derive(Debug, Default)]
struct Unwritten {
    records: Vec<(String, Rejoined)>,
}

impl Unwritten {
    fn push(&mut self, url: &str, rejoined: Rejoined) {
        self.records.push((url.to_owned(), rejoined));
    }

    /// Writes every record with `write`, keeping those that failed for the next
    /// call.
    async fn flush<F, Fut>(&mut self, mut write: F)
    where
        F: FnMut(String, Rejoined) -> Fut,
        Fut: std::future::Future<Output = Result<(), String>>,
    {
        let mut left = Vec::new();
        for (url, rejoined) in std::mem::take(&mut self.records) {
            if let Err(e) = write(url.clone(), rejoined.clone()).await {
                tracing::warn!(
                    how = rejoined.how,
                    "database watch: a rejoin record is not written yet: {e}"
                );
                left.push((url, rejoined));
            }
        }
        self.records = left;
    }
}

/// Watches the databases of `cell`'s role every [`CHECK_EVERY`] for as long as
/// the agent runs; `host` names this host in the rejoin record.
pub fn spawn(cell: Arc<RoleCell>, host: String) {
    tokio::spawn(async move {
        let mut streak = Streak::new(CONFIRMATIONS);
        let mut gave_up: Option<u64> = None;
        let mut said_split = false;
        let mut said_unexplained = false;
        let mut unwritten = Unwritten::default();
        let mut tick = tokio::time::interval(CHECK_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            unwritten
                .flush(|url, rejoined| {
                    let host = host.clone();
                    async move { record(&url, &host, &rejoined).await }
                })
                .await;
            let Some(role) = cell.get() else {
                continue;
            };
            if gave_up == Some(cell.generation()) {
                continue;
            }
            let (local, peer) = tokio::join!(read_side(&role.local_url), read_side(&role.peer_url));
            match streak.observe(dbrole::judge(local, peer)) {
                Some(Judgement::OldPrimary { from, to }) => {
                    let Some(local) = local else { continue };
                    tracing::warn!(
                        from,
                        to,
                        "database watch: this host's database is the old primary — rejoining \
                         it as the standby of the other host's"
                    );
                    let rejoined = rejoin(&role, local, from, to).await;
                    match rejoined.how {
                        "failed" => {
                            tracing::error!(detail = %rejoined.detail, "database watch: the rejoin failed; a person rejoins it");
                            gave_up = Some(cell.generation());
                        }
                        how => tracing::warn!(
                            how,
                            discarded_bytes = rejoined.discarded_bytes(),
                            "database watch: rejoined as the standby"
                        ),
                    }
                    unwritten.push(&role.peer_url, rejoined);
                    streak = Streak::new(CONFIRMATIONS);
                }
                Some(Judgement::Unexplained { from, to }) => {
                    if !said_unexplained {
                        tracing::error!(
                            from,
                            to,
                            "database watch: the other host's database was promoted past this one \
                             without the fleet lease — this one may still be written, so it is \
                             kept; a person decides which one keeps its writes"
                        );
                        let unexplained = Rejoined::unsettled(
                            from,
                            to,
                            format!(
                                "the other host's database was promoted to timeline {to} without \
                                 the fleet lease; this host's database on timeline {from} is kept, \
                                 and a person decides which one keeps its writes"
                            ),
                        );
                        // On both: the fleet still writing this host's database
                        // reads it here, and a fleet taking the lease later reads it
                        // on the other.
                        unwritten.push(&role.local_url, unexplained.clone());
                        unwritten.push(&role.peer_url, unexplained);
                        said_unexplained = true;
                    }
                }
                Some(Judgement::Split { timeline }) => {
                    if !said_split {
                        tracing::error!(
                            timeline,
                            "database watch: both databases are primaries on one timeline — \
                             both were promoted; a person decides which one keeps its writes"
                        );
                        // On the other host's database: each host's agent writes to the
                        // other one, so whichever fleet is active sees it.
                        let split = Rejoined::unsettled(
                            timeline,
                            timeline,
                            format!(
                                "both databases are primaries on timeline {timeline}: both were \
                                 promoted, and a person decides which one keeps its writes"
                            ),
                        );
                        unwritten.push(&role.peer_url, split);
                        said_split = true;
                    }
                }
                _ => {
                    said_split = false;
                    said_unexplained = false;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(detail: &str) -> Rejoined {
        Rejoined {
            how: "failed",
            timeline_from: 1,
            timeline_to: 2,
            diverged_lsn: None,
            old_end_lsn: None,
            detail: detail.to_owned(),
        }
    }

    #[tokio::test]
    async fn a_record_that_failed_is_written_on_a_later_check() {
        let mut unwritten = Unwritten::default();
        unwritten.push("postgres://b/db", failed("first"));
        unwritten.push("postgres://a/db", failed("second"));
        let written = std::sync::Mutex::new(Vec::new());
        let refuse_b = std::sync::atomic::AtomicBool::new(true);
        let mut write = |url: String, rejoined: Rejoined| {
            let refused =
                url.contains("//b/") && refuse_b.load(std::sync::atomic::Ordering::Relaxed);
            if !refused {
                written.lock().unwrap().push((url, rejoined.detail));
            }
            async move {
                if refused {
                    Err("no answer".to_owned())
                } else {
                    Ok(())
                }
            }
        };
        unwritten.flush(&mut write).await;
        assert_eq!(unwritten.records.len(), 1, "the refused one waits");
        refuse_b.store(false, std::sync::atomic::Ordering::Relaxed);
        unwritten.flush(&mut write).await;
        assert!(unwritten.records.is_empty());
        assert_eq!(
            *written.lock().unwrap(),
            [
                ("postgres://a/db".to_owned(), "second".to_owned()),
                ("postgres://b/db".to_owned(), "first".to_owned())
            ]
        );
    }
}
