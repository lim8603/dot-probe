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
//! standby streams again, it sets the list back, and clears the alarm once a
//! renewal reads that standby synchronous.

use std::sync::atomic::{AtomicBool, Ordering};

use probe_proto::fleetsignal as pb;
use tokio::sync::{mpsc, oneshot, watch};

use crate::ledger::Ledger;
use crate::serve::ServerCommand;
use crate::witness::NoticeDesk;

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

/// The protection once `step` is carried out, or `None` to leave it as it was.
/// Setting the list does not make a standby synchronous: one whose name the list
/// misses streams on asynchronously, so protection is claimed only once a
/// renewal reads a synchronous standby ([`Step::Keep`]).
#[must_use]
pub fn protection_after(step: &Step) -> Option<Protection> {
    match step {
        Step::Release => Some(Protection::Unprotected),
        Step::Keep(protection) => Some(*protection),
        Step::Protect | Step::Misnamed => None,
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

    /// Bring `ledger`'s replication in step after a vote heard `reported`. A
    /// failure is logged and left to the next renewal.
    pub async fn reconcile(&self, ledger: &Ledger, reported: pb::StandbyDb) {
        let _ = self.bring_in_step(ledger, reported).await;
    }

    /// Right after this fleet promoted its database: with no standby attached, empty
    /// the list before anything commits — the old primary cannot stream here until it
    /// is rewound, and the witness granting the lease is the vote that heard it.
    ///
    /// # Errors
    ///
    /// The database could not be read or its list not emptied: every commit,
    /// the migration's included, would then wait on a standby that is not there.
    pub async fn release_if_alone(&self, ledger: &Ledger) -> Result<(), String> {
        self.bring_in_step(ledger, pb::StandbyDb::Behind).await
    }

    async fn bring_in_step(&self, ledger: &Ledger, reported: pb::StandbyDb) -> Result<(), String> {
        let now = match read(ledger).await {
            Ok(now) => now,
            Err(e) => {
                tracing::debug!("replication: could not read the database's standbys: {e}");
                return Err(format!("could not read the database's standbys: {e}"));
            }
        };
        let step = decide(&now, reported);
        match &step {
            Step::Release => {
                if let Err(e) = set_names(ledger, "").await {
                    tracing::error!("replication: could not empty synchronous_standby_names: {e}");
                    return Err(format!("could not empty synchronous_standby_names: {e}"));
                }
                tracing::error!(
                    "replication: no standby attached — emptied synchronous_standby_names so \
                     that commits go on; this host's database is unprotected"
                );
            }
            Step::Protect => {
                if let Err(e) = set_names(ledger, &self.names).await {
                    tracing::error!("replication: could not set synchronous_standby_names: {e}");
                    return Err(format!("could not set synchronous_standby_names: {e}"));
                }
                tracing::info!(names = %self.names, "replication: a standby streams — set the synchronous list");
                self.said_misnamed.store(false, Ordering::Relaxed);
            }
            Step::Misnamed => {
                if !self.said_misnamed.swap(true, Ordering::Relaxed) {
                    tracing::error!(
                        names = %now.names,
                        "replication: a standby streams but is not synchronous — \
                         synchronous_standby_names names no attached standby, and commits wait"
                    );
                }
            }
            Step::Keep(_) => {}
        }
        if let Some(protection) = protection_after(&step) {
            self.set(protection);
        }
        Ok(())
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
                    .send(ServerCommand::FleetCondition {
                        code: STANDBY_LOST_CODE,
                        text: Some((message, params)),
                    })
                    .await
                    .is_ok();
            } else if now == Protection::Protected && raised {
                raised = commands
                    .send(ServerCommand::FleetCondition {
                        code: STANDBY_LOST_CODE,
                        text: None,
                    })
                    .await
                    .is_err();
            }
            if protection.changed().await.is_err() {
                return;
            }
        }
    });
}

/// Alarm code of the pair's database events: an old primary that rejoined as the
/// standby, or a database state a person must settle.
pub const DB_REJOINED_CODE: &str = "fleet_db_rejoined";

/// The alarm a witness notice raises, or `None` for a code this build does not know.
#[must_use]
pub fn notice_alarm(notice: &pb::PairNotice) -> Option<crate::fleet_core::FleetAlarmText> {
    let code = match notice.code.as_str() {
        DB_REJOINED_CODE => DB_REJOINED_CODE,
        _ => return None,
    };
    let params = notice
        .params
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Some((code, notice.message.clone(), params))
}

/// Raise each notice the witness sends with the renewals ([`NoticeDesk`]) as an alarm,
/// and mark it raised once the fleet loop has, for the next renewal to acknowledge.
pub fn spawn_notice_alarms(desk: &'static NoticeDesk, commands: mpsc::Sender<ServerCommand>) {
    let Some(mut notices) = desk.take_receiver() else {
        return;
    };
    tokio::spawn(async move {
        while let Some(notice) = notices.recv().await {
            let Some(alarm) = notice_alarm(&notice) else {
                tracing::warn!(code = %notice.code, "replication: a witness notice of an unknown kind");
                desk.raised(notice.id);
                continue;
            };
            let (noted, applied) = oneshot::channel();
            let sent = commands
                .send(ServerCommand::FleetEvent {
                    event: alarm,
                    noted: Some(noted),
                })
                .await;
            if sent.is_err() || applied.await.is_err() {
                return;
            }
            desk.raised(notice.id);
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
    fn protection_is_claimed_only_once_a_standby_reads_synchronous() {
        assert_eq!(
            protection_after(&Step::Protect),
            None,
            "a set list is not a synchronous standby"
        );
        assert_eq!(
            protection_after(&Step::Misnamed),
            None,
            "a misnamed standby leaves the alarm up"
        );
        assert_eq!(
            protection_after(&Step::Keep(Protection::Protected)),
            Some(Protection::Protected)
        );
        assert_eq!(
            protection_after(&Step::Release),
            Some(Protection::Unprotected)
        );
    }

    #[tokio::test]
    async fn a_release_that_cannot_reach_the_database_says_so() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(500))
            .connect_lazy("postgres://probe@127.0.0.1:1/nowhere")
            .expect("a lazy pool");
        let ledger = Ledger::from_pool(pool);
        let guard = SyncGuard::new(DEFAULT_SYNC_NAMES.to_owned());
        assert!(guard.release_if_alone(&ledger).await.is_err());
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
