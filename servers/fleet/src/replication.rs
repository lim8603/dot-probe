//! The active fleet keeps its own database's synchronous replication in step
//! with the standby host's database, in a pair that keeps a database per host.
//! See ADR-081.
//!
//! A primary whose synchronous standby is gone holds every commit until its
//! `synchronous_standby_names` is emptied. So with every renewal the active fleet
//! looks at its database: with no standby attached, and once a renewal or beat
//! that said so was heard by a vote, it empties the list and raises
//! [`STANDBY_LOST_CODE`] — the standby fleet will not claim and the witness will
//! not promote, so nothing written unprotected is lost to a failover. Once a
//! standby streams again, it sets the list back and clears the alarm.

use std::sync::atomic::{AtomicBool, Ordering};

use probe_proto::fleetsignal as pb;
use tokio::sync::{mpsc, watch};

use crate::ledger::Ledger;
use crate::serve::ServerCommand;

/// `FLEET_SYNC_STANDBY_NAMES`: the `synchronous_standby_names` the active
/// fleet sets while a standby streams.
pub const ENV_SYNC_NAMES: &str = "FLEET_SYNC_STANDBY_NAMES";

/// Unless `FLEET_SYNC_STANDBY_NAMES` names others: any standby, which is the
/// other host's in a pair.
pub const DEFAULT_SYNC_NAMES: &str = "*";

/// Alarm code of an active fleet running with no synchronous standby.
pub const STANDBY_LOST_CODE: &str = "fleet_standby_lost";

/// Whether the active fleet's commits are on the other host's database too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// Not looked at yet.
    Unknown,
    /// A synchronous standby confirms every commit.
    Protected,
    /// No synchronous standby: commits are on this host only.
    Unprotected,
}

/// How the database's replication stands, as one query reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replication {
    /// `synchronous_standby_names` now.
    pub names: String,
    /// Standbys attached (any walsender state).
    pub attached: i64,
    /// Whether one has caught up and streams.
    pub streaming: bool,
}

/// What to do about a database's replication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Empty the list: no standby to wait for.
    Release,
    /// Set the list: a standby streams.
    Protect,
    /// Nothing to change; the protection as it stands.
    Keep(Protection),
    /// A standby streams under a set list and is not synchronous: the names
    /// match no standby.
    Misnamed,
}

/// Decide from `now` and the report the last heard renewal carried. The list is
/// emptied only with no standby attached — one catching up becomes synchronous
/// by itself — and only once `reported` told a vote the standby is not synchronous.
#[must_use]
pub fn decide(now: &Replication, reported: pb::StandbyDb) -> Step {
    let set = !now.names.trim().is_empty();
    match (set, now.attached, now.streaming) {
        (true, 0, _) if reported == pb::StandbyDb::Behind => Step::Release,
        (false, _, true) => Step::Protect,
        (false, _, false) => Step::Keep(Protection::Unprotected),
        (true, _, true) if reported != pb::StandbyDb::Synchronous => Step::Misnamed,
        (true, _, true) => Step::Keep(Protection::Protected),
        // Lost and not told yet, or a standby catching up.
        (true, _, false) => Step::Keep(Protection::Unknown),
    }
}

/// Keeps the active fleet's database replication in step: see the module.
#[derive(Debug)]
pub struct SyncGuard {
    names: String,
    state: watch::Sender<Protection>,
    said_misnamed: AtomicBool,
}

impl SyncGuard {
    /// A guard that sets `names` while a standby streams.
    #[must_use]
    pub fn new(names: String) -> Self {
        Self {
            names,
            state: watch::Sender::new(Protection::Unknown),
            said_misnamed: AtomicBool::new(false),
        }
    }

    /// Reads `FLEET_SYNC_STANDBY_NAMES`; blank or unset is [`DEFAULT_SYNC_NAMES`].
    #[must_use]
    pub fn from_env_value(raw: Option<&str>) -> Self {
        let names = raw
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(DEFAULT_SYNC_NAMES);
        Self::new(names.to_owned())
    }

    /// The protection as it changes.
    #[must_use]
    pub fn watch(&self) -> watch::Receiver<Protection> {
        self.state.subscribe()
    }

    fn set(&self, protection: Protection) {
        if protection != Protection::Unknown {
            self.state.send_if_modified(|p| {
                let changed = *p != protection;
                *p = protection;
                changed
            });
        }
    }

    /// Bring `ledger`'s replication in step after a vote heard `reported`.
    pub async fn reconcile(&self, ledger: &Ledger, reported: pb::StandbyDb) {
        let now = match read(ledger).await {
            Ok(now) => now,
            Err(e) => {
                tracing::debug!("replication: could not read the database's standbys: {e}");
                return;
            }
        };
        match decide(&now, reported) {
            Step::Release => match set_names(ledger, "").await {
                Ok(()) => {
                    tracing::error!(
                        "replication: no standby attached — emptied synchronous_standby_names so \
                         that commits go on; this host's database is unprotected"
                    );
                    self.set(Protection::Unprotected);
                }
                Err(e) => {
                    tracing::error!("replication: could not empty synchronous_standby_names: {e}");
                }
            },
            Step::Protect => match set_names(ledger, &self.names).await {
                Ok(()) => {
                    tracing::info!(names = %self.names, "replication: a standby streams — synchronous again");
                    self.said_misnamed.store(false, Ordering::Relaxed);
                    self.set(Protection::Protected);
                }
                Err(e) => {
                    tracing::error!("replication: could not set synchronous_standby_names: {e}");
                }
            },
            Step::Misnamed => {
                if !self.said_misnamed.swap(true, Ordering::Relaxed) {
                    tracing::error!(
                        names = %now.names,
                        "replication: a standby streams but is not synchronous — \
                         synchronous_standby_names names no attached standby, and commits wait"
                    );
                }
            }
            Step::Keep(protection) => self.set(protection),
        }
    }

    /// Right after this fleet promoted its database: with no standby attached, empty
    /// the list before anything commits — the old primary cannot stream here until it
    /// is rewound, and the witness granting the lease is the vote that heard it.
    pub async fn release_if_alone(&self, ledger: &Ledger) {
        self.reconcile(ledger, pb::StandbyDb::Behind).await;
    }
}

async fn read(ledger: &Ledger) -> Result<Replication, sqlx::Error> {
    let (names, attached, streaming): (String, i64, bool) = sqlx::query_as(
        "SELECT current_setting('synchronous_standby_names'), \
                (SELECT count(*) FROM pg_stat_replication), \
                (SELECT coalesce(bool_or(state = 'streaming'), false) FROM pg_stat_replication)",
    )
    .fetch_one(ledger.pool())
    .await?;
    Ok(Replication {
        names,
        attached,
        streaming,
    })
}

async fn set_names(ledger: &Ledger, names: &str) -> Result<(), sqlx::Error> {
    // A utility statement takes no parameters: the value is quoted here.
    let quoted = names.replace('\'', "''");
    sqlx::query(&format!(
        "ALTER SYSTEM SET synchronous_standby_names = '{quoted}'"
    ))
    .execute(ledger.pool())
    .await?;
    sqlx::query("SELECT pg_reload_conf()")
        .execute(ledger.pool())
        .await?;
    Ok(())
}

/// Raise [`STANDBY_LOST_CODE`] while `protection` says unprotected, and clear it
/// when a standby is synchronous again.
pub fn spawn_protection_alarms(
    mut protection: watch::Receiver<Protection>,
    commands: mpsc::Sender<ServerCommand>,
    host: String,
) {
    tokio::spawn(async move {
        let mut raised = false;
        loop {
            let now = *protection.borrow_and_update();
            if now == Protection::Unprotected && !raised {
                let message = format!(
                    "The active fleet on host {host} runs with no synchronous standby — its \
                     commits are on this host only, and the pair does not fail over on its own"
                );
                let params = crate::fleet_core::alarm_params([("host", host.clone())]);
                raised = commands
                    .send(ServerCommand::FleetAlarm((
                        STANDBY_LOST_CODE,
                        message,
                        params,
                    )))
                    .await
                    .is_ok();
            } else if now == Protection::Protected && raised {
                raised = commands
                    .send(ServerCommand::ClearFleetAlarm(STANDBY_LOST_CODE))
                    .await
                    .is_err();
            }
            if protection.changed().await.is_err() {
                return;
            }
        }
    });
}

/// Alarm code of an old primary that rejoined as the active fleet's standby.
pub const DB_REJOINED_CODE: &str = "fleet_db_rejoined";

/// An old primary's rejoin as its host's agent recorded it in `ledger.db_rejoins`.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Rejoin {
    pub id: i64,
    pub host: String,
    /// `rewind`, `basebackup` or `failed`.
    pub how: String,
    /// WAL the old primary had past the divergence, dropped by the rejoin.
    pub discarded_bytes: Option<i64>,
    pub detail: String,
}

impl Rejoin {
    /// The alarm this rejoin raises: its message and parameters.
    #[must_use]
    pub fn alarm(&self) -> crate::fleet_core::FleetAlarmText {
        let bytes = self.discarded_bytes.unwrap_or(0);
        let message = match self.how.as_str() {
            "failed" => format!(
                "The database on host {} could not rejoin the pair as a standby — the pair \
                 runs unprotected until a person rejoins it: {}",
                self.host, self.detail
            ),
            how => format!(
                "The old primary database on host {} rejoined the pair as a standby ({how}); \
                 {bytes} byte(s) of its WAL past the failover were dropped — only writes no \
                 one was told were committed",
                self.host
            ),
        };
        let mut params = crate::fleet_core::alarm_params([
            ("host", self.host.clone()),
            ("how", self.how.clone()),
            ("bytes", bytes.to_string()),
            ("detail", self.detail.clone()),
        ]);
        if self.how == "failed" {
            params.insert("variant".to_owned(), "failed".to_owned());
        }
        (DB_REJOINED_CODE, message, params)
    }
}

/// Rejoins not alarmed yet, oldest first.
///
/// # Errors
///
/// The ledger could not be read.
pub async fn unalarmed_rejoins(ledger: &Ledger) -> Result<Vec<Rejoin>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, host, how, discarded_bytes, detail FROM ledger.db_rejoins
          WHERE alarmed_at IS NULL ORDER BY id",
    )
    .fetch_all(ledger.pool())
    .await
}

/// Marks rejoin `id` alarmed.
///
/// # Errors
///
/// The ledger could not be written.
pub async fn mark_alarmed(ledger: &Ledger, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE ledger.db_rejoins SET alarmed_at = now() WHERE id = $1")
        .bind(id)
        .execute(ledger.pool())
        .await?;
    Ok(())
}

/// Raise an alarm for every rejoin the host agents record, every `period`.
///
/// Apart from the lease renewal: a slow ledger delays the alarm, never the
/// renewal. A row is marked only once its alarm reached the fleet loop, so a
/// fleet that dies in between leaves it to the next active one.
pub fn spawn_rejoin_alarms(
    ledger: Ledger,
    commands: mpsc::Sender<ServerCommand>,
    period: std::time::Duration,
) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(period);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let rejoins = match unalarmed_rejoins(&ledger).await {
                Ok(rejoins) => rejoins,
                Err(e) => {
                    tracing::debug!("replication: could not read the recorded rejoins: {e}");
                    continue;
                }
            };
            for rejoin in rejoins {
                if commands
                    .send(ServerCommand::FleetAlarm(rejoin.alarm()))
                    .await
                    .is_err()
                {
                    return;
                }
                if let Err(e) = mark_alarmed(&ledger, rejoin.id).await {
                    tracing::warn!(
                        id = rejoin.id,
                        "replication: could not mark a rejoin alarmed: {e}"
                    );
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(names: &str, attached: i64, streaming: bool) -> Replication {
        Replication {
            names: names.to_owned(),
            attached,
            streaming,
        }
    }

    #[test]
    fn a_lost_standby_is_released_only_once_a_vote_heard_it() {
        assert_eq!(
            decide(&at("*", 0, false), pb::StandbyDb::Behind),
            Step::Release
        );
        assert_eq!(
            decide(&at("*", 0, false), pb::StandbyDb::Synchronous),
            Step::Keep(Protection::Unknown),
            "the vote heard synchronous: not told yet"
        );
        assert_eq!(
            decide(&at("*", 0, false), pb::StandbyDb::Unknown),
            Step::Keep(Protection::Unknown),
            "unknown tells nobody it fell behind"
        );
    }

    #[test]
    fn a_catching_up_standby_keeps_the_list() {
        assert_eq!(
            decide(&at("*", 1, false), pb::StandbyDb::Behind),
            Step::Keep(Protection::Unknown)
        );
        assert_eq!(
            decide(&at("", 1, false), pb::StandbyDb::Behind),
            Step::Keep(Protection::Unprotected)
        );
    }

    #[test]
    fn a_streaming_standby_is_made_synchronous() {
        assert_eq!(
            decide(&at("", 1, true), pb::StandbyDb::Behind),
            Step::Protect
        );
        assert_eq!(
            decide(&at(" ", 1, true), pb::StandbyDb::Behind),
            Step::Protect
        );
        assert_eq!(
            decide(&at("*", 1, true), pb::StandbyDb::Synchronous),
            Step::Keep(Protection::Protected)
        );
        assert_eq!(
            decide(&at("FIRST 1 (fleet_x)", 1, true), pb::StandbyDb::Behind),
            Step::Misnamed
        );
    }

    #[test]
    fn no_standby_and_no_list_is_unprotected() {
        assert_eq!(
            decide(&at("", 0, false), pb::StandbyDb::Behind),
            Step::Keep(Protection::Unprotected)
        );
    }

    #[test]
    fn names_default_to_any_standby() {
        assert_eq!(SyncGuard::from_env_value(None).names, "*");
        assert_eq!(SyncGuard::from_env_value(Some("  ")).names, "*");
        assert_eq!(
            SyncGuard::from_env_value(Some(" FIRST 1 (fleet_b) ")).names,
            "FIRST 1 (fleet_b)"
        );
    }
}
